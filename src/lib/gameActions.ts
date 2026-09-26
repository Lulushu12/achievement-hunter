import { api } from "./api";
import { errMsg } from "./format";
import { live } from "./stores/live.svelte";
import { go } from "./stores/router.svelte";
import { notify, type MenuItem } from "./stores/ui.svelte";

export async function run<T>(what: string, p: Promise<T>): Promise<T | undefined> {
  try {
    return await p;
  } catch (e) {
    notify.error(what, errMsg(e));
    return undefined;
  }
}

/** Like `run` for commands that return nothing: resolves to whether it succeeded. */
export async function attempt(what: string, p: Promise<unknown>): Promise<boolean> {
  try {
    await p;
    return true;
  } catch (e) {
    notify.error(what, errMsg(e));
    return false;
  }
}

interface GameLike {
  id: string;
  name: string;
  favorite: boolean;
  hidden: boolean;
}

export function gameMenuItems(
  g: GameLike,
  memberOf: number[],
  opts: { onNewCollection?: () => void; open?: boolean } = {},
): MenuItem[] {
  const items: MenuItem[] = [];
  if (opts.open !== false) {
    items.push({ label: "Open", icon: "chevron-right", onclick: () => go("/game/" + encodeURIComponent(g.id)) });
  }
  items.push(
    {
      label: g.favorite ? "Remove from favorites" : "Add to favorites",
      icon: g.favorite ? "star-fill" : "star",
      onclick: () => run("Couldn't update favorite", api.updateGame(g.id, { favorite: !g.favorite })),
    },
    {
      label: g.hidden ? "Unhide from library" : "Hide from library",
      icon: g.hidden ? "eye" : "eye-off",
      onclick: () => run("Couldn't update game", api.updateGame(g.id, { hidden: !g.hidden })),
    },
    {
      label: "Find achievement lists…",
      icon: "search",
      onclick: () => go("/add", { q: g.name, attach: g.id }),
    },
    { separator: true },
    { header: "Collections" },
  );
  for (const c of live.collections) {
    const member = memberOf.includes(c.id);
    items.push({
      label: c.name,
      checked: member,
      color: c.color,
      onclick: () => run("Couldn't update collection", api.setGameCollection(g.id, c.id, !member)),
    });
  }
  if (opts.onNewCollection) {
    items.push({ label: "New collection…", icon: "plus", onclick: opts.onNewCollection });
  }
  return items;
}
