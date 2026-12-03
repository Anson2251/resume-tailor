/**
 * Public entry for the agent tool set. The implementations live in
 * `src/agent/tools/`, split by domain; this module keeps the historical import
 * path stable for callers (`useAgentChat.ts`, `AgentPanel.vue`, tests).
 */

export { agentToolsFor } from './tools/index'
export { patchNoteInList } from './tools/notes'
export type { JobMutations, PatchResult } from './tools/types'
