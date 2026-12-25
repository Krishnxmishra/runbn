import type { Listing } from "./api";

/**
 * Finds catalog models named in a reply, in the order they appear. Only real models match, so a
 * name the AI made up never gets an Install button. Spelling may vary: "Qwen3.5-4B" is "Qwen3.5 4B".
 */
export function mentioned(text: string, models: Listing[], skip?: string): Listing[] {
  let rest = text;
  const found: { at: number; model: Listing }[] = [];
  // Longest first, so "Ministral 3 8B Reasoning" isn't also counted as "Ministral 3 8B".
  for (const model of [...models].sort((a, b) => b.name.length - a.name.length)) {
    const words = model.name.split(" ").map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    const pattern = new RegExp(`(?<![\\w.])${words.join("[\\s_*\\u2011-]*")}(?![\\w]|\\.\\d)`, "gi");
    const at = rest.search(pattern);
    if (at < 0) continue;
    rest = rest.replace(pattern, (match) => " ".repeat(match.length));
    if (model.id !== skip) found.push({ at, model });
  }
  return found.sort((a, b) => a.at - b.at).map((f) => f.model);
}
