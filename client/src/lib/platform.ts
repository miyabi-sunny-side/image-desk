// The system the page runs on, told in one place: the keys of macOS differ from the others'.

/** What the browser says of the system it runs on. */
export interface Told {
  userAgentData?: { platform?: string };
  platform?: string;
}

/** Whether the page runs on macOS, by what `told` (the browser's navigator) says. */
export function onMac(told: Told = navigator as Told): boolean {
  const platform = told.userAgentData?.platform ?? told.platform ?? "";
  return /mac/i.test(platform);
}
