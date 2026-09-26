// Shared library data + live backend event wiring. Views read `live.*Version` inside an
// $effect to refetch their own data when the backend says something changed.
import { api, events, img, on } from "../api";
import { debounce, errMsg } from "../format";
import type { Collection, DiscoveredGame, Friend, GameSummary, NowPlaying, UnlockEvent } from "../types";
import { gameHref } from "./router.svelte";
import { toast } from "./ui.svelte";

class LiveStore {
  games = $state<GameSummary[]>([]);
  gamesLoaded = $state(false);
  gamesError = $state<string | null>(null);
  collections = $state<Collection[]>([]);
  nowPlaying = $state<NowPlaying[]>([]);
  discovered = $state<DiscoveredGame[]>([]);
  friends = $state<Friend[]>([]);

  libraryVersion = $state(0);
  discoveryVersion = $state(0);
  friendsVersion = $state(0);
  lastUnlock = $state<UnlockEvent | null>(null);

  newDiscovered = $derived(this.discovered.filter((d) => !d.dismissed && !d.gameId).length);
  pendingFriends = $derived(this.friends.filter((f) => !f.approved).length);

  #started = false;

  async refreshGames() {
    try {
      const [games, collections] = await Promise.all([api.listGames(), api.listCollections()]);
      this.games = games;
      this.collections = collections;
      this.gamesError = null;
    } catch (e) {
      this.gamesError = errMsg(e);
    }
    this.gamesLoaded = true;
  }

  async refreshNowPlaying() {
    try {
      this.nowPlaying = await api.nowPlaying();
    } catch {
      /* backend not ready — keep last known */
    }
  }

  async refreshDiscovered() {
    try {
      this.discovered = await api.listDiscovered();
    } catch {
      /* ignore */
    }
  }

  async refreshFriends() {
    try {
      this.friends = await api.listFriends();
    } catch {
      /* ignore */
    }
  }

  #libraryChanged = debounce(() => {
    this.libraryVersion++;
    this.refreshGames();
    this.refreshNowPlaying();
  }, 250);

  #discoveryChanged = debounce(() => {
    this.discoveryVersion++;
    this.refreshDiscovered();
  }, 250);

  start() {
    if (this.#started) return;
    this.#started = true;
    this.refreshGames();
    this.refreshNowPlaying();
    this.refreshDiscovered();
    this.refreshFriends();

    const sub = (p: Promise<unknown>) => p.catch(() => {});
    sub(on(events.libraryChanged, () => this.#libraryChanged()));
    sub(on(events.discoveryChanged, () => this.#discoveryChanged()));
    sub(
      on(events.friendsChanged, () => {
        this.friendsVersion++;
        this.refreshFriends();
      }),
    );
    sub(
      on<unknown>(events.nowPlaying, (p) => {
        if (Array.isArray(p)) this.nowPlaying = p as NowPlaying[];
        this.refreshNowPlaying();
        this.#libraryChanged();
      }),
    );
    sub(
      on<UnlockEvent>(events.unlock, (ev) => {
        this.lastUnlock = ev;
        toast({
          kind: "unlock",
          title: ev.achievement.name,
          body: `${ev.gameName} · ${ev.unlockedCount}/${ev.totalCount}${ev.isCompletion ? " · Completed!" : ""}`,
          icon: img(ev.achievement.icon) ?? null,
          href: gameHref(ev.gameId),
          timeout: 6000,
        });
        this.#libraryChanged();
      }),
    );
  }

  collection(id: number): Collection | undefined {
    return this.collections.find((c) => c.id === id);
  }

  isPlaying(gameId: string): boolean {
    return this.nowPlaying.some((n) => n.gameId === gameId);
  }
}

export const live = new LiveStore();
