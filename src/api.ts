import { invoke } from "@tauri-apps/api/core";

export interface ClusterInfo {
  id: string;
  name: string;
  hosts: string[];
  auth: string;
  username: string;
  hasPassword: boolean;
  hasApiKey: boolean;
  skipTlsVerify: boolean;
  createdAt: number;
}

export interface SearchResp {
  status: number;
  tookMs: number;
  body: any;
}

export interface RawResp {
  status: number;
  tookMs: number;
  body: any;
}

export interface AiModelInfo {
  id: string;
  name: string;
  provider: string;
  baseUrl: string;
  model: string;
  hasApiKey: boolean;
}

export const api = {
  listClusters: () => invoke<ClusterInfo[]>("list_clusters"),
  saveCluster: (input: any) => invoke<ClusterInfo>("save_cluster", { input }),
  deleteCluster: (id: string) => invoke<void>("delete_cluster", { id }),
  testCluster: (input: any) =>
    invoke<{ ok: boolean; message?: string; version?: string; clusterName?: string }>("test_cluster", { input }),

  clusterHealth: (id: string) => invoke<any>("get_cluster_health", { id }),
  overview: (id: string) => invoke<any>("get_overview", { id }),
  nodes: (id: string) => invoke<any[]>("get_nodes", { id }),
  shards: (id: string) => invoke<any[]>("get_shards", { id }),
  indices: (id: string) => invoke<any[]>("get_indices", { id }),
  indexDetail: (id: string, index: string) => invoke<any>("get_index_detail", { id, index }),
  createIndex: (id: string, name: string, settings: any, mappings: any) =>
    invoke<any>("create_index", { id, name, settings, mappings }),
  deleteIndex: (id: string, index: string) => invoke<any>("delete_index", { id, index }),
  flushIndex: (id: string, index: string) => invoke<any>("flush_index", { id, index }),
  forcemergeIndex: (id: string, index: string) => invoke<any>("forcemerge_index", { id, index }),
  clearIndex: (id: string, index: string) => invoke<any>("clear_index", { id, index }),
  closeIndex: (id: string, index: string) => invoke<any>("close_index", { id, index }),
  openIndex: (id: string, index: string) => invoke<any>("open_index", { id, index }),
  search: (id: string, index: string, body: any) => invoke<SearchResp>("search_index", { id, index, body }),
  getDoc: (id: string, index: string, docId: string) =>
    invoke<{ status: number; body: any }>("get_document", { id, index, docId }),
  saveDoc: (id: string, index: string, docId: string, source: any) =>
    invoke<any>("save_document", { id, index, docId, source }),
  deleteDoc: (id: string, index: string, docId: string) => invoke<any>("delete_document", { id, index, docId }),
  rawRequest: (id: string, method: string, path: string, body: string | null) =>
    invoke<RawResp>("raw_request", { id, method, path, body }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  aiModels: () =>
    invoke<{ models: AiModelInfo[]; activeId: string }>("list_ai_models"),
  saveAiModel: (input: any) =>
    invoke<{ models: AiModelInfo[]; activeId: string }>("save_ai_model", { input }),
  deleteAiModel: (id: string) =>
    invoke<{ models: AiModelInfo[]; activeId: string }>("delete_ai_model", { id }),
  setActiveAiModel: (id: string) =>
    invoke<{ models: AiModelInfo[]; activeId: string }>("set_active_ai_model", { id }),
  testAiModel: (input: any) => invoke<{ ok: boolean; reply: string }>("test_ai_model", { input }),
  aiChat: (
    messages: { role: string; content: string }[],
    context: any,
    modelId: string | null,
    reasoningEffort: string | null
  ) =>
    invoke<{ content: string; model: string; modelName: string; modelId: string }>("ai_chat", {
      messages,
      context,
      modelId,
      reasoningEffort,
    }),
  aiSessions: () => invoke<{ sessions: any[]; activeId: string }>("list_ai_sessions"),
  saveAiSessions: (data: any) => invoke<void>("save_ai_sessions", { data }),
  saveDialog: (fileName: string, extension: string) =>
    invoke<string | null>("save_dialog", { fileName, extension }),
  exportData: (args: {
    id: string;
    index: string;
    queryBody: any;
    fields: string[];
    scope: string;
    from: number;
    size: number;
    format: string;
    filePath: string;
  }) => invoke<{ rows: number; path: string }>("export_data", args),
};

export function errMsg(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as any).message);
  return String(e);
}
