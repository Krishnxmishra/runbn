import { api, type FileFormat } from "./api";
import { artifactIn, baseName, pageFor, type Artifact } from "./artifacts";

// North America prints on Letter, everyone else on A4.
const letter = /-(US|CA|MX|PH)$/.test(navigator.language);

const savePdf = async (artifact: Artifact) => api.savePdf(baseName(artifact), await pageFor(artifact), letter);

/** The ways to save something, by the name on the button. Each returns the file name it used. */
export function formats(artifact: Artifact): Record<string, () => Promise<string>> {
  const name = baseName(artifact);
  switch (artifact.kind) {
    case "document":
      return {
        Word: async () => api.saveDocument(`${name}.docx`, await (await import("./word")).wordFile(artifact.code, artifact.title, letter)),
        PDF: () => savePdf(artifact),
      };
    case "table":
      return {
        Excel: async () => {
          const { parseTable, toCells } = await import("./table");
          return api.saveWorkbook(name, toCells(parseTable(artifact.code)));
        },
      };
    default:
      return { Save: () => api.saveArtifact(`${name}.${artifact.kind === "picture" ? "svg" : "html"}`, artifact.code) };
  }
}

/** Saves the file in an answer the way it was asked for. Returns its name, or nothing if there is no finished file. */
export async function saveAnswer(text: string, format: FileFormat): Promise<string | undefined> {
  const artifact = artifactIn(text);
  if (!artifact) return;
  if (format === "pdf") return savePdf(artifact);
  return formats(artifact)[format === "word" ? "Word" : "Excel"]?.();
}
