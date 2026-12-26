import { api, type Attachment } from "./api";

export const READABLE =
  ".pdf,.docx,.docm,.xlsx,.xlsm,.xls,.ods,.pptx,.odt,.odp,.rtf,.epub,.png,.jpg,.jpeg,.webp,.bmp,.gif,.tif,.tiff,.heic,.txt,.md,.csv,.tsv,.json,.xml,.html,.htm,.log,.srt,.tex,.yaml,.yml,.py,.js,.ts,.tsx,.jsx,.java,.kt,.c,.h,.cpp,.cs,.go,.rs,.rb,.php,.swift,.sql,.r,.sh,.ps1,.css";
const MAX_FILE = 50_000_000;

/** Reads the text out of a file, on this PC. Throws a sentence that explains what went wrong. */
export async function readFile(file: File, onScan: (done: number, total: number) => void): Promise<Attachment> {
  if (file.size > MAX_FILE) throw new Error(`${file.name} is larger than 50 MB. Try a smaller file.`);
  let bytes: Uint8Array;
  try {
    bytes = new Uint8Array(await file.arrayBuffer());
  } catch {
    throw new Error(`${file.name} couldn't be opened. Folders can't be added, only files.`);
  }
  if (/\.pdf$/i.test(file.name)) {
    const { readPdf } = await import("./pdf");
    return { name: file.name, ...(await readPdf(file.name, bytes, onScan)) };
  }
  return api.readDocument(file.name, bytes);
}
