use serde_json::json;
use std::path::Path;

#[path = "support/cdp.rs"]
mod cdp;

#[test]
fn chrome_args_include_required_headless_flags_and_exclude_single_process() {
    let args = cdp::chrome_args(Path::new("/tmp/test-profile"));

    for required in [
        "--remote-debugging-port=0",
        "--user-data-dir=/tmp/test-profile",
        "--window-size=1280,800",
        "--hide-scrollbars",
        "--no-first-run",
        "--no-default-browser-check",
        "--no-proxy-server",
        "--password-store=basic",
        "--use-mock-keychain",
        "--disable-gpu",
        "--disable-dev-shm-usage",
    ] {
        assert!(
            args.iter().any(|arg| arg == required),
            "missing required chrome flag {required}: {args:?}"
        );
    }
    assert!(
        !args.iter().any(|arg| arg.starts_with("--single-process")),
        "must not pass --single-process: {args:?}"
    );
}

#[test]
fn parse_ws_url_extracts_devtools_endpoint_from_stderr_log() {
    let log =
        "\nDevTools listening on ws://127.0.0.1:40359/devtools/browser/97ace592\n[WARNING] noise\n";
    assert_eq!(
        cdp::parse_ws_url(log).as_deref(),
        Some("ws://127.0.0.1:40359/devtools/browser/97ace592"),
        "should extract the DevTools WebSocket URL from stderr log"
    );
    assert_eq!(
        cdp::parse_ws_url("[WARNING] no endpoint yet\n"),
        None,
        "should return None until DevTools prints its listening URL"
    );
}

#[test]
fn normalize_cdp_url_handles_empty_valid_and_invalid_values() {
    assert_eq!(
        cdp::normalize_cdp_url(None),
        Ok(None),
        "unset CHROME_CDP_URL should launch a managed browser"
    );
    assert_eq!(
        cdp::normalize_cdp_url(Some("   ")),
        Ok(None),
        "blank CHROME_CDP_URL should launch a managed browser"
    );
    assert_eq!(
        cdp::normalize_cdp_url(Some(" ws://127.0.0.1:9222/devtools/browser/abc \n")),
        Ok(Some("ws://127.0.0.1:9222/devtools/browser/abc".to_owned())),
        "ws:// URL should be trimmed and accepted"
    );
    assert_eq!(
        cdp::normalize_cdp_url(Some("wss://example.test/devtools/browser/abc")),
        Ok(Some("wss://example.test/devtools/browser/abc".to_owned())),
        "wss:// URL should be accepted"
    );
    assert!(
        cdp::normalize_cdp_url(Some("http://127.0.0.1:9222")).is_err(),
        "non-WebSocket URL should be rejected"
    );
}

#[test]
fn truthy_follows_javascript_semantics() {
    for falsy in [json!(null), json!(false), json!(0), json!(0.0), json!("")] {
        assert!(!cdp::truthy(&falsy), "{falsy} should be falsy");
    }
    for truthy in [
        json!(true),
        json!(1),
        json!(-1),
        json!("ok"),
        json!([]),
        json!({}),
    ] {
        assert!(cdp::truthy(&truthy), "{truthy} should be truthy");
    }
}

#[test]
fn wrap_js_normalizes_args_and_guards_trailing_line_comments() {
    let no_args = cdp::wrap_js("return 1; // comment", &json!(null));
    assert!(
        no_args.contains("return 1; // comment\n}).apply(null, [])"),
        "null args should become [] and trailing comment must not swallow closing brace: {no_args}"
    );

    let single = cdp::wrap_js("return arguments[0];", &json!("card"));
    assert!(
        single.ends_with(".apply(null, [\"card\"])"),
        "scalar arg should be wrapped in a 1-element array: {single}"
    );

    let many = cdp::wrap_js("return arguments.length;", &json!([1, "two"]));
    assert!(
        many.ends_with(".apply(null, [1,\"two\"])"),
        "array args should be forwarded as-is: {many}"
    );
}

#[test]
fn key_spec_maps_navigation_modifiers_and_printable_keys() {
    let tab = cdp::key_spec("Tab").expect("Tab should be supported");
    assert_eq!(tab.code, "Tab", "Tab code should be Tab");
    assert_eq!(tab.virtual_key_code, 9, "Tab virtual key code should be 9");
    assert_eq!(tab.text, None, "Tab should not carry printable text");

    let enter = cdp::key_spec("Enter").expect("Enter should be supported");
    assert_eq!(enter.virtual_key_code, 13, "Enter key code should be 13");
    assert_eq!(
        enter.text.as_deref(),
        Some("\r"),
        "Enter should carry carriage return text"
    );

    let ctrl = cdp::key_spec("Control").expect("Control should be supported");
    assert_eq!(ctrl.modifier_bit, 2, "Control modifier bit should be 2");
    let shift = cdp::key_spec("Shift").expect("Shift should be supported");
    assert_eq!(shift.modifier_bit, 8, "Shift modifier bit should be 8");

    let arrow = cdp::key_spec("ArrowDown").expect("ArrowDown should be supported");
    assert_eq!(
        arrow.virtual_key_code, 40,
        "ArrowDown virtual key code should be 40"
    );

    let letter = cdp::key_spec("z").expect("lowercase letter should be supported");
    assert_eq!(letter.code, "KeyZ", "z code should be KeyZ");
    assert_eq!(
        letter.virtual_key_code, 90,
        "z virtual key code should be 90"
    );
    assert_eq!(
        letter.text.as_deref(),
        Some("z"),
        "lowercase letter should carry its character as text"
    );

    let slash = cdp::key_spec("/").expect("slash should be supported");
    assert_eq!(slash.code, "Slash", "/ code should be Slash");
    assert_eq!(
        slash.virtual_key_code, 191,
        "/ virtual key code should be 191"
    );

    assert_eq!(
        cdp::key_spec("UnknownKey"),
        None,
        "unsupported key should return None"
    );
}

#[test]
fn mouse_button_and_editing_commands_match_cdp_conventions() {
    assert_eq!(
        cdp::mouse_button(0),
        Some(("left", 1)),
        "button 0 should map to left / bit 1"
    );
    assert_eq!(
        cdp::mouse_button(1),
        Some(("middle", 4)),
        "button 1 should map to middle / bit 4"
    );
    assert_eq!(
        cdp::mouse_button(2),
        Some(("right", 2)),
        "button 2 should map to right / bit 2"
    );
    assert_eq!(
        cdp::mouse_button(9),
        None,
        "unknown button should return None"
    );

    assert_eq!(
        cdp::editing_commands(2, "z"),
        &["undo"],
        "Ctrl+z should emit the undo editing command"
    );
    assert!(
        cdp::editing_commands(0, "z").is_empty(),
        "unmodified z should not emit editing commands"
    );
    assert!(
        cdp::editing_commands(2, "r").is_empty(),
        "Ctrl+r should not emit editing commands"
    );
}
