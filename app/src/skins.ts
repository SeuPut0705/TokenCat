// The mascot's coats. The choice is a look, not hub state, so it lives in this browser's storage (like the
// theme, whose key is kept here too).

export type CatSkin = "snow" | "cheese" | "tuxedo" | "calico";

export const CAT_SKINS: readonly CatSkin[] = ["snow", "cheese", "tuxedo", "calico"];

export const SKIN_KEY = "tokencat.skin";
export const THEME_KEY = "tokencat.theme";

export function isCatSkin(value: unknown): value is CatSkin {
  return typeof value === "string" && (CAT_SKINS as readonly string[]).includes(value);
}

export function storedSkin(): CatSkin {
  try {
    const value = window.localStorage.getItem(SKIN_KEY);
    return isCatSkin(value) ? value : "snow";
  } catch {
    return "snow";
  }
}

export function storeSkin(skin: CatSkin): void {
  try {
    window.localStorage.setItem(SKIN_KEY, skin);
  } catch {
    // Private mode: the choice just lasts for this session.
  }
}
