// Sample backend for the web preview. Nothing here talks to a real server. Each part answers its own
// commands; the contract test checks that together they answer every command the app sends.
import { setupCommands } from "./setup";
import { gamesCommands } from "./games";
import { addonsCommands } from "./addons";
import { appsCommands } from "./apps";
import { savesCommands } from "./saves";
import { downloadsCommands } from "./downloads";
import { playCommands } from "./play";
import { settingsCommands } from "./settings";
import { accountsCommands } from "./accounts";
import { NOT_MINE, sleep } from "./core";

export { on } from "./core";
export { pickAddonFile, pickFolder, pickImageFile, pickSaveFile } from "./settings";

const parts = [setupCommands, gamesCommands, addonsCommands, appsCommands, savesCommands, downloadsCommands, playCommands, settingsCommands, accountsCommands];

export async function call<T>(cmd: string, args: any = {}): Promise<T> {
  await sleep(cmd === "list_games" ? 500 : 250);
  for (const part of parts) {
    const answer = await part<T>(cmd, args);
    if (answer !== NOT_MINE) return answer as T;
  }
  throw `Preview has no mock for ${cmd}`;
}
