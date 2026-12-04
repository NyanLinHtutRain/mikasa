export const isMac = navigator.userAgent.includes("Mac");

const macNames: Record<string, string> = {
  CommandOrControl: "Cmd",
  Control: "Ctrl",
  Alt: "Option",
};

const otherNames: Record<string, string> = {
  CommandOrControl: "Ctrl",
  Super: "Win",
};

/** A Tauri accelerator such as `CommandOrControl+Shift+V` as people read it. */
export function displayHotkey(accelerator: string): string {
  const names = isMac ? macNames : otherNames;
  return accelerator
    .split("+")
    .map((part) => names[part] ?? part)
    .join("+");
}
