import { open } from "@tauri-apps/plugin-dialog";
import {
  type CleanRequest_Deserialize as CleanRequest,
  commands,
  type OutputLocation,
} from "../../bindings";
import { strings } from "../../strings";

/** Starts the Word export in the saved output folder, or one the user picks; returns what to announce. */
export async function saveAsWord(
  request: CleanRequest,
  location: OutputLocation,
): Promise<string> {
  const saved = location === "nextToOriginal" ? null : location.folder;
  const folder = saved ?? (await open({ directory: true }));
  if (!folder) return "";
  const result = await commands.saveCleanedDocx(request, folder);
  return result.status === "error" ? result.error.message : strings.savingWord;
}
