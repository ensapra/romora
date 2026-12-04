// The player's GitHub sign-in, used only to vote on how well each option plays a game.
// Reading scores needs no account.
import { api, openUrl, type DeviceCode } from "./api";

export const github = $state({
  loaded: false,
  available: false,
  login: null as string | null,
  /** Set while waiting for the player to enter the code on GitHub. */
  code: null as DeviceCode | null,
  error: "",
});

let run = 0;

/** Called whenever a GitHub account becomes known (app start or a new sign-in). */
export const onSignedIn = new Set<() => void>();
const signedIn = () => {
  onSignedIn.forEach((f) => f());
  // Votes made before signing in (or while offline) go up now.
  api.uploadVotes().catch(() => {});
};

export async function loadGithub() {
  try {
    const a = await api.githubAccount();
    github.available = a.voting_available;
    github.login = a.login;
    if (a.login) signedIn();
  } catch {
    github.available = false;
  }
  github.loaded = true;
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function signIn() {
  const mine = ++run;
  github.error = "";
  try {
    const code = await api.githubSignInStart();
    if (mine !== run) return;
    github.code = code;
    void openUrl(code.verification_uri);
    let interval = Math.max(code.interval, 1) * 1000;
    const until = Date.now() + code.expires_in * 1000;
    while (mine === run && Date.now() < until) {
      await wait(interval);
      if (mine !== run) return;
      const r = await api.githubSignInPoll(code.device_code);
      if (r.status === "done") {
        github.login = r.login;
        signedIn();
        break;
      }
      if (r.interval) interval = r.interval * 1000;
    }
    if (mine === run && !github.login) github.error = "The code expired. Try again.";
  } catch (e) {
    if (mine === run) github.error = String(e);
  } finally {
    if (mine === run) github.code = null;
  }
}

export function cancelSignIn() {
  run++;
  github.code = null;
}

export async function signOut() {
  cancelSignIn();
  await api.githubSignOut();
  github.login = null;
}
