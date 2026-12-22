import type { Access } from "../lib/bindings/Access";
import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { emptyChat } from "../chat/chatState";
import { emptySessionChats, sessionChatsReducer } from "../chat/sessionChats";
import { DEFAULT_TITLE, titleFromMessage } from "../chat/title";
import { api } from "../lib/api";
import { confirmAction } from "../lib/confirm";
import type { Model, ProjectInfo, Provider, SessionData, SessionRef, Hosting } from "../lib/types";
import type { Attachment } from "../lib/bindings/Attachment";
import { useWorkspaceOrder } from "./useWorkspaceOrder";
import { pickFile } from "../lib/pickFile";

const sameRef = (a: SessionRef | null, b: SessionRef | null) =>
  !!a && !!b && a.project === b.project && a.sessionId === b.sessionId;

/** App-level state and actions: projects, the open session, and its chat. */
export function useSpecsApp() {
  const [projects, setProjects] = useState<ProjectInfo[]>([]);
  const ordered = useWorkspaceOrder(projects);
  const addProject = ordered.addProject;
  const addSession = ordered.addSession;
  const [selected, setSelected] = useState<SessionRef | null>(null);
  const [session, setSession] = useState<SessionData | null>(null);
  // Every session's chat, so one can keep answering while another is open.
  const [chats, dispatch] = useReducer(sessionChatsReducer, emptySessionChats);
  const chat = {
    ...((selected && chats.chats[selected.sessionId]) || emptyChat),
    plan: chats.plan,
  };
  const [error, setError] = useState<string | null>(null);
  const [diagramDetached, setDiagramDetached] = useState(false);
  const [models, setModels] = useState<Model[]>([]);
  const [selectedModel, setSelectedModel] = useState("");
  // Reasoning effort for the next message ("" = the CLI's default); remembered across runs.
  const [effort, setEffortState] = useState(() => {
    try {
      return localStorage.getItem("effort") ?? "";
    } catch {
      return "";
    }
  });
  const setEffort = useCallback((value: string) => {
    setEffortState(value);
    try {
      localStorage.setItem("effort", value);
    } catch {
      // Not remembered; still used for this run.
    }
  }, []);

  const reloadModels = useCallback(async () => {
    try {
      const list = await api.listModels();
      setModels(list);
      setSelectedModel((current) => {
        const usable = list.filter((m) => !m.locked);
        return usable.some((m) => m.id === current) ? current : (usable[0]?.id ?? "");
      });
    } catch (e) {
      setError(String(e));
    }
  }, []);
  // A session belongs to the provider of its first message ("Claude", "Antigravity").
  const sessionProvider =
    session?.meta.started && session.meta.provider ? displayName(session.meta.provider) : undefined;
  useEffect(() => {
    if (!sessionProvider) return;
    setSelectedModel((current) => {
      const own = models.filter((m) => m.provider === sessionProvider && !m.locked);
      return own.some((m) => m.id === current) ? current : (own[0]?.id ?? current);
    });
  }, [sessionProvider, models]);

  // Read inside the event listener, which is registered only once.
  const selectedRef = useRef<SessionRef | null>(null);
  selectedRef.current = selected;

  const refresh = useCallback(async () => {
    try {
      setProjects(await api.listProjects());
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    refresh();
    reloadModels();
    const unlisten = api.onChatEvent(({ sessionId, event }) => {
      dispatch({ type: "event", sessionId, event });
      if (event.kind === "finished") refresh();
    });
    const unlistenDocked = api.onDiagramDocked(() => setDiagramDetached(false));
    // Logging in happens in a terminal window: unlock its models when the user comes back.
    window.addEventListener("focus", reloadModels);
    return () => {
      window.removeEventListener("focus", reloadModels);
      unlisten.then((stop) => stop());
      unlistenDocked.then((stop) => stop());
    };
  }, [refresh, reloadModels]);

  const openTitle = session?.meta.title;
  useEffect(() => {
    if (diagramDetached && selected && openTitle) {
      api.openDiagramWindow(selected, openTitle).catch((e) => setError(String(e)));
    }
  }, [diagramDetached, selected, openTitle]);

  const open = useCallback(async (ref: SessionRef) => {
    setSelected(ref);
    // Never pair the new selection with the previous session's data while loading.
    setSession(null);
    try {
      const [data, running] = await Promise.all([
        api.loadSession(ref),
        // The backend knows which turns are still going, also after a UI reload.
        api.runningSessions().catch(() => [] as string[]),
      ]);
      setSession(data);
      dispatch({
        type: "opened",
        sessionId: ref.sessionId,
        transcript: data.transcript,
        running: running.includes(ref.sessionId),
      });
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const close = useCallback(() => {
    setSelected(null);
    setSession(null);
  }, []);

  const createProject = useCallback(
    async (name: string) => {
      await api.createProject(name);
      addProject(name);
      await refresh();
    },
    [refresh, addProject],
  );

  const createSession = useCallback(
    async (project: string) => {
      try {
        const meta = await api.createSession(project, DEFAULT_TITLE);
        addSession(meta.id);
        await refresh();
        await open({ project, sessionId: meta.id });
      } catch (e) {
        setError(String(e));
      }
    },
    [open, refresh, addSession],
  );

  /** A new session in a project, opened with its first message already sent. */
  const startSession = useCallback(
    async (project: string, text: string) => {
      try {
        const title = titleFromMessage(text) || DEFAULT_TITLE;
        const meta = await api.createSession(project, title);
        const ref = { project, sessionId: meta.id };
        addSession(meta.id);
        await refresh();
        await open(ref);
        dispatch({ type: "chat", sessionId: meta.id, action: { type: "sent", text } });
        await api.sendMessage(ref, text, selectedModel || null, effort || null);
      } catch (e) {
        setError(String(e));
      }
    },
    [open, refresh, addSession, selectedModel, effort],
  );

  /** Rename a project; an open session of it is closed, since its place changed. */
  const renameProject = useCallback(
    async (project: string, name: string) => {
      await api.renameProject(project, name);
      if (selectedRef.current?.project === project) close();
      await refresh();
    },
    [close, refresh],
  );

  /** A new session without a project (Ctrl+N). */
  const newSession = useCallback(() => createSession(""), [createSession]);

  const pinSession = useCallback(
    async (ref: SessionRef, pinned: boolean) => {
      try {
        await api.pinSession(ref.sessionId, pinned);
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [refresh],
  );
  const pinProject = useCallback(
    async (project: string, pinned: boolean) => {
      try {
        await api.pinProject(project, pinned);
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [refresh],
  );

  /** Put a session in a project ("" = none); its files stay where they are. */
  const moveSession = useCallback(
    async (ref: SessionRef, project: string) => {
      try {
        await api.moveSession(ref.sessionId, project);
        if (sameRef(ref, selectedRef.current)) setSelected({ project, sessionId: ref.sessionId });
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [refresh],
  );

  const deleteSession = useCallback(
    async (ref: SessionRef) => {
      const title = projects
        .find((p) => p.name === ref.project)
        ?.sessions.find((s) => s.id === ref.sessionId)?.title;
      const ok = await confirmAction(
        `Delete "${title}" and its diagram? This cannot be undone.`,
        "Delete session",
      );
      if (!ok) return;
      try {
        await api.deleteSession(ref);
        if (sameRef(ref, selectedRef.current)) close();
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [close, projects, refresh],
  );

  /** Delete a project with all its sessions, after asking. */
  const deleteProject = useCallback(
    async (project: string) => {
      const count = projects.find((p) => p.name === project)?.sessions.length ?? 0;
      const ok = await confirmAction(
        `Delete the project "${project}" and its ${count} session${count === 1 ? "" : "s"}, with their diagrams? This cannot be undone.`,
        "Delete project",
      );
      if (!ok) return;
      try {
        await api.deleteProject(project);
        if (selectedRef.current?.project === project) close();
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [close, projects, refresh],
  );

  const renameSession = useCallback(
    async (ref: SessionRef, title: string) => {
      try {
        const meta = await api.renameSession(ref, title);
        if (sameRef(ref, selectedRef.current)) setSession((s) => (s ? { ...s, meta } : s));
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [refresh],
  );

  const send = useCallback(
    async (text: string, attachments?: Attachment[]) => {
      if (!selected || !session) return;
      const sessionId = selected.sessionId;
      dispatch({ type: "chat", sessionId, action: { type: "sent", text } });
      const provider = models.find((m) => m.id === selectedModel)?.provider;
      if (!session.meta.started && provider) {
        setSession((s) =>
          s && sameRef(selected, selectedRef.current)
            ? { ...s, meta: { ...s.meta, started: true, provider: provider.toLowerCase() as Provider } }
            : s,
        );
      }
      const isFirstMessage = !chat.items.some((i) => i.role === "user");
      const title = titleFromMessage(text);
      if (isFirstMessage && session.meta.title === DEFAULT_TITLE && title) {
        api.renameSession(selected, title).then(refresh, () => {});
      }
      try {
        if (attachments?.length)
          await api.sendMessage(selected, text, selectedModel || null, effort || null, attachments);
        else await api.sendMessage(selected, text, selectedModel || null, effort || null);
      } catch (e) {
        dispatch({ type: "chat", sessionId, action: { type: "sendFailed", message: String(e) } });
      }
    },
    [chat.items, effort, models, refresh, selected, selectedModel, session],
  );

  /** Attach any file; the app removes the personal data it recognises from its text. */
  const attach = useCallback(async (): Promise<Attachment | null> => {
    if (!selected) return null;
    const path = await pickFile("Attach a file", []);
    return path ? api.attachFile(selected, path) : null;
  }, [selected]);

  const setSessionDatabase = useCallback(
    /** `ref`: the session to change, when it may no longer be the open one. */
    async (database: string | null, ref: SessionRef | null = selected) => {
      if (!ref) return;
      try {
        await api.setSessionDatabase(ref, database);
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [refresh, selected],
  );

  const setSessionAccess = useCallback(
    async (access: Access) => {
      if (!selected) return;
      try {
        await api.setSessionAccess(selected.sessionId, access);
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [refresh, selected],
  );

  /** Where the client's Odoo runs and its version, saved together. */
  const setSessionTarget = useCallback(
    async (hosting: Hosting, version: string) => {
      if (!selected) return;
      try {
        await api.setSessionHosting(selected, hosting);
        await api.setSessionVersion(selected, version);
        await refresh();
      } catch (e) {
        setError(String(e));
      }
    },
    [refresh, selected],
  );

  const login = useCallback((provider: string) => {
    api.loginProvider(provider).catch((e) => setError(String(e)));
  }, []);

  const stop = useCallback(() => {
    if (selected) api.cancelTurn(selected.sessionId);
  }, [selected]);

  const detachDiagram = useCallback(() => setDiagramDetached(true), []);
  const dockDiagram = useCallback(() => {
    // The window's closing event switches the layout back (also when closed directly).
    api.dockDiagramWindow().catch((e) => setError(String(e)));
  }, []);

  return {
    projects: ordered.projects,
    reorderProject: ordered.reorderProject,
    reorderSession: ordered.reorderSession,
    sessionPosition: ordered.sessionPosition,
    selected,
    session,
    chat,
    /** Ids of the sessions whose assistant is answering right now. */
    runningSessions: Object.entries(chats.chats)
      .filter(([, c]) => c.running)
      .map(([id]) => id),
    error,
    dismissError: () => setError(null),
    open,
    close,
    createProject,
    newSession,
    moveSession,
    pinSession,
    pinProject,
    createSession,
    startSession,
    renameProject,
    deleteSession,
    deleteProject,
    renameSession,
    send,
    attach,
    stop,
    diagramDetached,
    detachDiagram,
    dockDiagram,
    models,
    selectedModel,
    setSelectedModel,
    reloadModels,
    effort,
    setEffort,
    login,
    setSessionDatabase,
    setSessionTarget,
    setSessionAccess,
    refresh,
    sessionProvider,
  };
}

/** "antigravity" -> "Antigravity", as providers are named in the model list. */
function displayName(providerId: Provider) {
  return providerId.charAt(0).toUpperCase() + providerId.slice(1);
}
