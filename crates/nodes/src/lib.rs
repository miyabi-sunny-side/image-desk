//! The custom nodes of ComfyUI that image-desk owns (`nodes/` of the repository), as an installer
//! puts them into ComfyUI's `custom_nodes/`: each by the name of its folder there, with the files
//! ComfyUI loads, what it needs (`requirements.txt`) and its notice. Their tests stay in the
//! repository.

/// A file of a node: its name in the node's folder, and what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct File {
    pub name: &'static str,
    pub text: &'static str,
}

/// A custom node: the name of its folder in `custom_nodes/`, and its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node {
    pub name: &'static str,
    pub files: &'static [File],
}

/// image-desk's node of BEN3, the tool that takes a picture's background out
/// (`BEN3RemoveBackground`). Its files keep their order, which a checksum of them follows.
pub const BEN3: Node = Node {
    name: "image-desk-ben3",
    files: &[
        File {
            name: "__init__.py",
            text: include_str!("../../../nodes/image-desk-ben3/__init__.py"),
        },
        File {
            name: "compat.py",
            text: include_str!("../../../nodes/image-desk-ben3/compat.py"),
        },
        File {
            name: "model.py",
            text: include_str!("../../../nodes/image-desk-ben3/model.py"),
        },
        File {
            name: "requirements.txt",
            text: include_str!("../../../nodes/image-desk-ben3/requirements.txt"),
        },
        File {
            name: "LICENSE",
            text: include_str!("../../../nodes/image-desk-ben3/LICENSE"),
        },
    ],
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_file_of_the_folder_but_the_tests_is_published_by_its_name() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../nodes")
            .join(BEN3.name);
        let mut on_disk: Vec<String> = std::fs::read_dir(&folder)
            .expect("the node's folder is there")
            .map(|entry| {
                let name = entry.expect("its folder is read").file_name();
                name.into_string().expect("a file's name is UTF-8")
            })
            // its tests, and what Python leaves of them
            .filter(|name| !name.starts_with("test_") && name != "__pycache__")
            .collect();
        on_disk.sort();
        let mut published: Vec<&str> = BEN3.files.iter().map(|file| file.name).collect();
        published.sort_unstable();
        assert_eq!(
            published, on_disk,
            "the files published are those of the folder"
        );
        for file in BEN3.files {
            let text = std::fs::read_to_string(folder.join(file.name)).expect("a file is read");
            assert!(file.text == text, "{} holds what its file holds", file.name);
        }
    }
}
