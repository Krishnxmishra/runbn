import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { edited, withoutFileMarks, type Artifact } from "./lib/artifacts";
import { normaliseMath } from "./lib/math";
import { saveAnswer } from "./lib/saving";
import { api, makesPictures, type Catalog, type Conversation, type Download, type FileFormat, type Hardware, type Installed, type Message } from "./lib/api";

export type View = { page: "chat"; chatId: string | null } | { page: "models" } | { page: "installed" } | { page: "connect" };

export interface Reply {
  chatId: string;
  phase: "loading" | "reading" | "searching" | "thinking" | "writing" | "painting" | "saving";
  painting?: { model: string; share: number };
  /** A long file is read in portions. */
  portion?: { part: number; total: number };
}

function useAppState() {
  const [hardware, setHardware] = useState<Hardware | null>(null);
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [installed, setInstalled] = useState<Installed[] | null>(null);
  const [downloads, setDownloads] = useState<Record<string, Download>>({});
  const [chats, setChats] = useState<Conversation[]>([]);
  const [opened, setOpened] = useState<Record<string, Conversation>>({});
  const [reply, setReply] = useState<Reply | null>(null);
  const [replyError, setReplyError] = useState<{ chatId: string; text: string } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [view, setView] = useState<View>({ page: "chat", chatId: null });
  const [modelId, setModelId] = useState(() => localStorage.getItem("model") ?? "");
  const [artifact, setArtifact] = useState<Artifact | null>(null);
  const [cutShort, setCutShort] = useState<string | null>(null);
  const deleted = useRef(new Set<string>());

  const fail = useCallback((error: unknown) => setNotice(String(error)), []);

  const loadCatalog = useCallback(async (refresh = false) => {
    setCatalogLoading(true);
    setCatalogError(null);
    try {
      setCatalog(await api.models(refresh));
    } catch (error) {
      setCatalogError(String(error));
    } finally {
      setCatalogLoading(false);
    }
  }, []);

  useEffect(() => {
    api.hardware().then(setHardware).catch(fail);
    api.installed().then(setInstalled).catch(fail);
    api.conversations().then(setChats).catch(fail);
    api
      .downloads()
      .then((list) => setDownloads((now) => ({ ...Object.fromEntries(list.map((d) => [d.id, d])), ...now })))
      .catch(fail);
    void loadCatalog();
    const unlisten = api.onDownload((download) => {
      setDownloads((now) => {
        const { [download.id]: _, ...others } = now;
        const finished = download.state === "done" || download.state === "cancelled";
        return finished ? others : { ...others, [download.id]: download };
      });
      if (download.state === "done") {
        api
          .installed()
          .then((list) => {
            setInstalled(list);
            // Image models are used when a picture is asked for, so they don't take over the chat.
            const fresh = list.find((m) => m.id === download.id);
            if (fresh && !makesPictures(fresh)) setModelId((current) => current || fresh.id);
          })
          .catch(fail);
        // There is less room on the drive now, so work out again what fits.
        void loadCatalog();
      }
    });
    const unlistenChat = api.onChat((id) => {
      if (deleted.current.has(id)) return;
      api.conversations().then(setChats).catch(fail);
      // Only chats that were opened before are kept here. Others load when they're opened.
      api
        .conversation(id)
        .then((chat) => setOpened((now) => (now[id] ? { ...now, [id]: chat } : now)))
        .catch(fail);
    });
    return () => {
      void unlisten.then((stop) => stop());
      void unlistenChat.then((stop) => stop());
    };
  }, [fail, loadCatalog]);

  useEffect(() => {
    const chosen = installed?.find((m) => m.id === modelId);
    // Start with a chat model next time, even if this session ended on pictures.
    if (chosen && !makesPictures(chosen)) localStorage.setItem("model", chosen.id);
  }, [modelId, installed]);

  /** The chosen model if it is still installed, otherwise any other, preferably one that chats. */
  const model = installed?.find((m) => m.id === modelId) ?? installed?.find((m) => !makesPictures(m)) ?? installed?.[0] ?? null;

  const install = useCallback(
    async (id: string) => {
      const listing = catalog?.models.find((m) => m.id === id);
      setDownloads((now) => ({
        ...now,
        [id]: {
          id,
          name: listing?.name ?? id,
          state: "downloading",
          received: 0,
          total: listing?.size ?? 0,
          bytesPerSecond: 0,
          secondsLeft: null,
          error: null,
        },
      }));
      try {
        await api.install(id);
      } catch (error) {
        setDownloads(({ [id]: _, ...others }) => others);
        fail(error);
      }
    },
    [catalog, fail],
  );

  const resume = useCallback(
    (id: string) => {
      setDownloads((now) => ({ ...now, [id]: { ...now[id], state: "downloading", error: null } }));
      api.resume(id).catch((error) => {
        setDownloads((now) => ({ ...now, [id]: { ...now[id], state: "paused" } }));
        fail(error);
      });
    },
    [fail],
  );

  const cancel = useCallback(
    (id: string) => {
      setDownloads(({ [id]: _, ...others }) => others);
      api.cancel(id).catch(fail);
    },
    [fail],
  );

  const deleteModel = useCallback(
    async (id: string) => {
      await api.deleteModel(id).catch(fail);
      setInstalled(await api.installed());
      void loadCatalog();
    },
    [fail, loadCatalog],
  );

  const openChat = useCallback(
    async (chatId: string | null) => {
      setArtifact(null);
      if (chatId && !opened[chatId]) {
        try {
          const chat = await api.conversation(chatId);
          setOpened((now) => ({ [chatId]: chat, ...now }));
        } catch (error) {
          return fail(error);
        }
      }
      setView({ page: "chat", chatId });
    },
    [opened, fail],
  );

  const send = useCallback(
    async (chat: Conversation, think: boolean) => {
      const { id } = chat;
      let answer: Message = { role: "assistant", content: "" };
      let wanted: FileFormat | undefined;
      let redraw: ReturnType<typeof setTimeout> | undefined;
      const withAnswer = () => ({ ...chat, updated: Date.now(), messages: [...chat.messages, answer] });
      const store = async (value: Conversation) => {
        if (deleted.current.has(id)) return;
        setOpened((now) => ({ ...now, [id]: value }));
        setChats((now) => [{ ...value, messages: [] }, ...now.filter((c) => c.id !== id)]);
        await api.saveConversation(value).catch(fail);
      };

      setReplyError(null);
      setCutShort(null);
      setView({ page: "chat", chatId: id });
      setReply({ chatId: id, phase: "reading" });
      const mine = (phase: Reply["phase"]) =>
        setReply((now) => (now?.chatId === id && (now.phase !== phase || now.portion) ? { chatId: id, phase } : now));
      await store(chat);
      try {
        await api.send(chat.modelId, chat.messages, think, (event) => {
          if (event.type === "loading") mine("loading");
          else if (event.type === "done") setCutShort(event.truncated ? id : null);
          else if (event.type === "save") wanted = event.format;
          else if (event.type === "ready") mine("reading");
          else if (event.type === "portion") {
            const { part, total } = event;
            setReply((now) => (now?.chatId === id ? { chatId: id, phase: "reading", portion: { part, total } } : now));
          }
          else if (event.type === "searching") mine("searching");
          else if (event.type === "painting") {
            // Finishing the picture takes about as long as one more step.
            const painting = { model: event.model, share: event.step / (event.total + 1) };
            setReply((now) => (now?.chatId === id ? { chatId: id, phase: "painting", painting } : now));
          } else if (event.type === "partial") answer = { ...answer, partial: true };
          else if (event.type === "picture") answer = { ...answer, picture: event.picture };
          else if (event.type === "thinking" || event.type === "text") {
            mine(event.type === "text" ? "writing" : "thinking");
            answer =
              event.type === "text"
                ? { ...answer, content: answer.content + event.text }
                : { ...answer, thinking: (answer.thinking ?? "") + event.text };
            // Words arrive faster than they can be drawn, so draw a few at a time.
            redraw ??= setTimeout(() => {
              redraw = undefined;
              if (!deleted.current.has(id)) setOpened((now) => ({ ...now, [id]: withAnswer() }));
            }, 60);
          }
        });
        if (wanted) {
          mine("saving");
          const saved = await saveAnswer(answer.content, wanted);
          if (saved) answer = { ...answer, saved };
        }
      } catch (error) {
        setReplyError({ chatId: id, text: String(error) });
      } finally {
        clearTimeout(redraw);
        if (answer.content || answer.thinking || answer.picture) await store(withAnswer());
        setReply((now) => (now?.chatId === id ? null : now));
      }
    },
    [fail],
  );

  /** Changes the text of an open document, in the chat as well, so the model knows about it. */
  const editArtifact = useCallback(
    async (chatId: string, before: Artifact, code: string) => {
      setArtifact(edited(before, code));
      const chat = opened[chatId];
      if (!chat) return;
      const messages = [...chat.messages];
      for (let i = messages.length - 1; i >= 0; i--) {
        if (messages[i].role !== "assistant") continue;
        // What is shown was tidied up first, so look for it in the original and in the tidy version.
        const text = [messages[i].content, normaliseMath(withoutFileMarks(messages[i].content))].find((t) => t.includes(before.code));
        if (text === undefined) continue;
        const at = text.lastIndexOf(before.code);
        messages[i] = { ...messages[i], content: text.slice(0, at) + code + text.slice(at + before.code.length) };
        const changed = { ...chat, messages };
        setOpened((now) => ({ ...now, [chatId]: changed }));
        await api.saveConversation(changed).catch(fail);
        return;
      }
    },
    [opened, fail],
  );

  const deleteChat = useCallback(
    async (id: string) => {
      deleted.current.add(id);
      if (reply?.chatId === id) void api.stop();
      setChats((now) => now.filter((c) => c.id !== id));
      setView((now) => (now.page === "chat" && now.chatId === id ? { page: "chat", chatId: null } : now));
      await api.deleteConversation(id).catch(fail);
    },
    [reply, fail],
  );

  return {
    hardware, catalog, catalogError, catalogLoading, loadCatalog,
    installed, downloads, install, resume, cancel, deleteModel, pause: api.pause,
    model, setModelId,
    chats, opened, openChat, send, deleteChat, reply, replyError, setReplyError,
    artifact, setArtifact, editArtifact, cutShort,
    notice, setNotice,
    view, setView,
  };
}

const Context = createContext<ReturnType<typeof useAppState> | null>(null);

export function AppProvider({ children }: { children: ReactNode }) {
  const state = useAppState();
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const value = useMemo(() => state, Object.values(state));
  return <Context.Provider value={value}>{children}</Context.Provider>;
}

export function useApp() {
  const value = useContext(Context);
  if (!value) throw new Error("useApp needs AppProvider");
  return value;
}
