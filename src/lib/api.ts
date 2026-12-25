import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Category = "chat" | "coding" | "reasoning" | "writing" | "images";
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

export interface Message {
  role: "user" | "assistant";
  content: string;
  thinking?: string;
  picture?: Picture;
}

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
  | { type: "painting"; model: string; step: number; total: number }
  | { type: "picture"; picture: Picture }
  | { type: "thinking"; text: string }
  | { type: "text"; text: string }
  | { type: "done"; truncated: boolean };

/** Image models make pictures instead of chatting. */
export const makesPictures = (model: { categories: Category[] }) => model.categories.includes("images");

export const pictureUrl = (file: string) => convertFileSrc(file, "picture");

export const api = {
  hardware: () => invoke<Hardware>("detect_hardware"),
  models: (refresh: boolean) => invoke<Catalog>("list_models", { refresh }),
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
