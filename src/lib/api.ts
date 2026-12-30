import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Category = "chat" | "coding" | "reasoning" | "writing" | "images" | "video";
export type Rating = "great" | "well" | "slow" | "no";

export interface Gpu {
  name: string;
  vram: number;
  shared: number;
  unified: boolean;
  accelerated: boolean;
}

export interface Hardware {
  os: string;
  cpu: string;
  cores: number;
  ramTotal: number;
  ramAvailable: number;
  gpus: Gpu[];
  diskFree: number;
  diskTotal: number;
}

export interface Listing {
  id: string;
  name: string;
  creator: string;
  description: string;
  categories: Category[];
  created: string;
  size: number;
  quant: string;
  quality: string;
  recommended: boolean;
  /** Who put it on Hugging Face, for models found by searching. */
  uploader: string | null;
  fit: {
    rating: Rating;
    memory: number;
    tokensPerSecond: number;
    context: number;
    reason: string;
    enoughDisk: boolean;
    closeApps: boolean;
  };
}

export interface Catalog {
  models: Listing[];
  offline: boolean;
}

export interface Installed {
  id: string;
  name: string;
  creator: string;
  description: string;
  categories: Category[];
  quant: string;
  size: number;
  canThink: boolean;
}

export interface Download {
  id: string;
  name: string;
  state: "downloading" | "verifying" | "paused" | "done" | "cancelled" | "failed";
  received: number;
  total: number;
  bytesPerSecond: number;
  secondsLeft: number | null;
  error: string | null;
}

export interface Picture {
  file: string;
  prompt: string;
  model: string;
}

export interface Attachment {
  name: string;
  text: string;
  /** The end is missing because the file is enormous. */
  cut?: boolean;
}

/** A spreadsheet cell on its way to Excel. */
export type Cell =
  | { type: "text"; value: string }
  | { type: "number"; value: number; format?: string }
  | { type: "formula"; formula: string; value: number; format?: string };

export interface Message {
  role: "user" | "assistant";
  content: string;
  thinking?: string;
  picture?: Picture;
  files?: Attachment[];
  /** The files were too long, so this answer is based on parts of them. */
  partial?: boolean;
  /** The file made from this answer, by its name in the Downloads folder. */
  saved?: string;
}

/** The kinds of file someone can ask for by name. */
export type FileFormat = "pdf" | "word" | "excel" | "powerpoint";

/** The size of a PDF page. */
export type Paper = "a4" | "letter" | "slides";

export interface Conversation {
  id: string;
  title: string;
  modelId: string;
  updated: number;
  messages: Message[];
}

/** Work another app handed to a local model. */
export interface Job {
  state: "running" | "done" | "stopped" | "failed";
  client: string;
  model: string;
  file: string;
  output: string;
  done: number;
  total: number;
  failed: number[];
  secondsLeft: number | null;
  error: string | null;
}

export interface ConnectStatus {
  enabled: boolean;
  /** Full path of runbn, for the other app's settings. */
  program: string;
  clients: string[];
  job: Job | null;
}

export type ReplyEvent =
  | { type: "loading" }
  | { type: "ready" }
  | { type: "searching" }
  | { type: "partial" }
  | { type: "portion"; part: number; total: number }
  | { type: "painting"; model: string; step: number; total: number }
  | { type: "picture"; picture: Picture }
  | { type: "thinking"; text: string }
  | { type: "text"; text: string }
  | { type: "save"; format: FileFormat }
  | { type: "done"; truncated: boolean };

/** Image models make pictures instead of chatting. */
export const makesPictures = (model: { categories: Category[] }) => model.categories.includes("images");

export const makesVideos = (model: { categories: Category[] }) => model.categories.includes("video");

/** The rest make something from a description. */
export const chats = (model: { categories: Category[] }) => !makesPictures(model) && !makesVideos(model);

/** Videos are kept with the pictures. */
export const isVideo = (picture: Picture) => picture.file.endsWith(".webm");

export const pictureUrl = (file: string) => convertFileSrc(file, "picture");

/** Sends a file as it is. Headers only carry plain letters, so the name is escaped. */
function sendFile<T>(command: string, name: string, bytes: Uint8Array, headers: Record<string, string> = {}) {
  const plain = JSON.stringify(name).replace(/[^ -~]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`);
  return invoke<T>(command, bytes, { headers: { name: plain, ...headers } });
}

export const api = {
  hardware: () => invoke<Hardware>("detect_hardware"),
  models: (refresh: boolean) => invoke<Catalog>("list_models", { refresh }),
  search: (query: string) => invoke<Catalog>("search_models", { query }),
  install: (id: string) => invoke<void>("install_model", { id }),
  pause: (id: string) => invoke<void>("pause_download", { id }),
  resume: (id: string) => invoke<void>("resume_download", { id }),
  cancel: (id: string) => invoke<void>("cancel_download", { id }),
  installed: () => invoke<Installed[]>("list_installed"),
  downloads: () => invoke<Download[]>("list_downloads"),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  conversations: () => invoke<Conversation[]>("list_conversations"),
  conversation: (id: string) => invoke<Conversation>("load_conversation", { id }),
  saveConversation: (conversation: Conversation) => invoke<void>("save_conversation", { conversation }),
  deleteConversation: (id: string) => invoke<void>("delete_conversation", { id }),
  /** Hands a page to the sandbox and returns the address to load it from. */
  preview: (html: string) => invoke<string>("preview_artifact", { html }),
  saveArtifact: (name: string, content: string) => invoke<string>("save_artifact", { name, content }),
  savePicture: (file: string, name: string) => invoke<string>("save_picture", { file, name }),
  readDocument: (name: string, bytes: Uint8Array) => sendFile<Attachment>("read_document", name, bytes),
  /** Recognises the text on scanned pages of a PDF. */
  readScans: (name: string, bytes: Uint8Array, pages: number[]) => sendFile<string[]>("read_scans", name, bytes, { pages: JSON.stringify(pages) }),
  onScanned: (handler: (done: number, total: number) => void) => listen<[number, number]>("scanned", (event) => handler(...event.payload)),
  saveDocument: (name: string, bytes: Uint8Array) => sendFile<string>("save_document", name, bytes),
  saveWorkbook: (name: string, rows: Cell[][]) => invoke<string>("save_workbook", { name, rows }),
  savePdf: (name: string, html: string, paper: Paper) => invoke<string>("save_pdf", { name, html, paper }),
  openSaved: (name: string, folder: boolean) => invoke<void>("open_saved", { name, folder }),
  stop: () => invoke<void>("stop_reply"),
  send(modelId: string, messages: Message[], think: boolean, onEvent: (event: ReplyEvent) => void) {
    const events = new Channel<ReplyEvent>();
    events.onmessage = onEvent;
    return invoke<void>("send_message", { modelId, messages, think, events });
  },
  /** The newer version, if there is one. */
  checkUpdate: () => invoke<string | null>("check_update"),
  installUpdate(onProgress: (share: number) => void) {
    const progress = new Channel<number>();
    progress.onmessage = onProgress;
    return invoke<void>("install_update", { progress });
  },
  connectStatus: () => invoke<ConnectStatus>("connect_status"),
  setConnect: (enabled: boolean) => invoke<void>("set_connect", { enabled }),
  stopJob: () => invoke<void>("stop_job"),
  onConnect: (handler: () => void) => listen("connect", handler),
  /** Another app added to a chat. */
  onChat: (handler: (id: string) => void) => listen<string>("chat", (event) => handler(event.payload)),
  onDownload: (handler: (download: Download) => void) =>
    listen<Download>("download", (event) => handler(event.payload)),
};
