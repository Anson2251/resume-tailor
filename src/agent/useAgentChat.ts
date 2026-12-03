import { computed, effectScope, ref, watch, type EffectScope, type Ref } from 'vue'
import { contentText, type Message } from '@earendil-works/pi-ai'
import { Agent, type AgentMessage, type ThinkingLevel } from '@earendil-works/pi-agent-core'
import type { Job, MasterResume } from '../data/types'
import type { ChatThread } from './threads'
import { uid } from '../data/resume'
import { getApiKey } from './keyring'
import { CHARS_PER_TOKEN, DEFAULT_MODEL, contextCharsFor, resolveModel, streamFn, type ModelChoice } from './models'
import { resolveSystemPrompt, loadAgentSettings } from './agentSettings'
import {
	draftingPartials,
	getChildren,
	getDefaultLeaf,
	getParent,
	getPathTo,
	markToolRunning,
	removeMessage,
	syncDraftingCalls,
	type ChatMsg,
} from './threads'
import {
	activeConversation,
	pushMessage,
	touchConversation,
	JD_NOTICE_PREFIX,
	type Conversation,
} from './conversations'
import { agentToolsFor, type JobMutations } from './tools'
import { composeSystemPrompt } from './context'
import { jdFingerprint, jdSourceLabel } from './jd'

// Re-exported for callers/tests that used to import it from here; the
// definition moved next to the ingest path so `jd.ts` never imports the chat.
export { jdFingerprint }

function agentText(msg: AgentMessage): string {
	const m = msg as { content?: unknown }
	if (typeof m.content === 'string') return m.content
	if (Array.isArray(m.content)) {
		try {
			return contentText(m.content as Parameters<typeof contentText>[0])
		} catch {
			return ''
		}
	}
	return ''
}

/**
 * First assistant node of the run containing `id`: a run chains one node per
 * assistant turn (wisp-pro parity — the backend emits a new message per tool
 * round), so walk back over assistant nodes to the run start. Used to branch
 * retries/regenerations at the run level instead of mid-chain.
 */
export function runStartId(thread: ChatThread, id: string): string {
	let cur = id
	for (;;) {
		const parent = getParent(thread, cur)
		if (typeof parent !== 'string') break
		const pm = thread.messages[parent]
		if (!pm || pm.role !== 'assistant') break
		cur = parent
	}
	return cur
}

/**
 * Provider-reported token usage for one assistant turn, taken from the API
 * response (`message_end`). Each turn is one API call, so these numbers are
 * per-call, not cumulative — and `input` counts only *uncached* input tokens
 * for that call (the SDK normalizes every provider as
 * `input = prompt - cacheRead - cacheWrite`, and prompt-cache breakpoints
 * are set automatically, so most of a long conversation lands in `cacheRead`).
 * Use `callWindowInputTokens` for the context-window footprint; `lastUsage`
 * itself stays the raw per-call report. Null until the first response lands
 * (the panel falls back to a transcript estimate) and whenever the active
 * branch changes.
 */
export interface TurnUsage {
	input: number
	output: number
	cacheRead: number
	cacheWrite: number
	totalTokens: number
}

/**
 * Full input-side footprint of one API call — the tokens that call occupied
 * in the context window. Metering `input` alone collapses once caching kicks
 * in, because cached tokens are reported separately in `cacheRead`/`cacheWrite`.
 */
export function callWindowInputTokens(usage: TurnUsage): number {
	return usage.input + usage.cacheRead + usage.cacheWrite
}

const TOOL_ARGS_DISPLAY_CHARS = 16000
// Kept generous so JSON results stay parseable for the tree view (a cut-off
// payload fails JSON.parse and falls back to plain text rendering).
const TOOL_RESULT_DISPLAY_CHARS = 8000
// Stored reasoning is display-only (the live transcript keeps full blocks),
// but still bounded so persisted threads stay small.
const REASONING_DISPLAY_CHARS = 6000

function truncateDisplay(text: string, max: number): string {
	const clean = text.trim()
	if (clean.length <= max) return clean
	return `${clean.slice(0, max).trimEnd()}…`
}

function summarizeToolArgs(args: unknown): string | undefined {
	if (args === undefined || args === null) return undefined
	try {
		const raw = typeof args === 'string' ? args : JSON.stringify(args)
		if (!raw || raw === '{}') return undefined
		return truncateDisplay(raw, TOOL_ARGS_DISPLAY_CHARS)
	} catch {
		return undefined
	}
}

function toolResultDisplay(result: unknown): { text?: string; isError?: boolean } {
	const r = result as { content?: unknown; isError?: unknown } | null | undefined
	if (!r || typeof r !== 'object') return {}
	let text: string | undefined
	try {
		const content = (r as { content?: unknown }).content
		if (typeof content === 'string') text = content
		else if (Array.isArray(content)) {
			text = contentText(content as Parameters<typeof contentText>[0])
		}
	} catch {
		text = undefined
	}
	const out: { text?: string; isError?: boolean } = {}
	if (text?.trim()) out.text = truncateDisplay(text, TOOL_RESULT_DISPLAY_CHARS)
	const isError = (r as { isError?: unknown }).isError
	if (isError === true) out.isError = true
	return out
}

/** Thinking-block text of an assistant message (ignored by contentText). */
function agentReasoning(msg: AgentMessage): string {
	const content = (msg as { content?: unknown }).content
	if (!Array.isArray(content)) return ''
	try {
		return content
			.filter(
				(block): block is { type: 'thinking'; thinking: unknown } =>
					!!block && typeof block === 'object' && (block as { type?: unknown }).type === 'thinking',
			)
			.map((block) => (typeof block.thinking === 'string' ? block.thinking : ''))
			.filter(Boolean)
			.join('\n')
	} catch {
		return ''
	}
}

function msgRole(msg: AgentMessage): string | undefined {
	return (msg as { role?: unknown }).role as string | undefined
}

function isToolResultMessage(msg: AgentMessage): boolean {
	return msgRole(msg) === 'toolResult'
}

function isFailedAssistant(msg: AgentMessage): boolean {
	if (msgRole(msg) !== 'assistant') return false
	const stop = (msg as { stopReason?: unknown }).stopReason
	return stop === 'error' || stop === 'aborted'
}

function toolCallIds(msg: AgentMessage): string[] {
	const content = (msg as { content?: unknown }).content
	if (!Array.isArray(content)) return []
	const ids: string[] = []
	for (const block of content) {
		if (block && typeof block === 'object' && (block as { type?: unknown }).type === 'toolCall') {
			const id = (block as { id?: unknown }).id
			if (typeof id === 'string' && id) ids.push(id)
		}
	}
	return ids
}

/**
 * Drop `toolResult` messages that have no matching pending assistant
 * `toolCall` — sending them alone is a 400 on OpenAI-compatible APIs.
 * Also drops an incomplete trailing batch: if a non-tool message arrives
 * while some tool calls are still unanswered, the preceding assistant turn
 * (and its partial results) is removed so the request stays valid.
 */
export function dropOrphanToolResults(msgs: AgentMessage[]): AgentMessage[] {
	const out: AgentMessage[] = []
	let pending = new Set<string>()
	let batchStart = -1
	for (const m of msgs) {
		if (isToolResultMessage(m)) {
			const id = (m as { toolCallId?: unknown }).toolCallId
			if (typeof id === 'string' && pending.has(id)) {
				pending.delete(id)
				out.push(m)
			}
			// else: orphan result from a truncated batch — drop it.
			continue
		}
		if (msgRole(m) === 'assistant') {
			// A new assistant turn while the previous batch is incomplete
			// means results went missing — excise that whole batch first.
			if (pending.size > 0 && batchStart >= 0) {
				out.splice(batchStart)
			}
			batchStart = out.length
			pending = new Set(toolCallIds(m))
			out.push(m)
			continue
		}
		if (pending.size > 0) {
			// A user (or other) message with unanswered tool calls: the
			// batch can never complete — excise it, keep the boundary msg.
			if (batchStart >= 0) {
				out.splice(batchStart)
				batchStart = -1
			}
			pending = new Set()
		}
		batchStart = -1
		out.push(m)
	}
	return out
}

/**
 * Truncation budget for one transcript message. Text alone undercounts
 * tool calls (their content blocks hold no `text`), so include the
 * serialized tool-call arguments and tool-result ids — otherwise the
 * truncator thinks tool turns are free and slices batches apart.
 */
function messageSize(msg: AgentMessage): number {
	// Thinking blocks carry no `text` but can dominate the context window —
	// count them too, or truncation under-budgets reasoning models.
	let size = agentText(msg).length + agentReasoning(msg).length + 1
	try {
		const content = (msg as { content?: unknown }).content
		if (Array.isArray(content)) {
			for (const block of content) {
				if (block && typeof block === 'object' && (block as { type?: unknown }).type === 'toolCall') {
					const b = block as { name?: unknown; arguments?: unknown }
					size += String(b.name ?? '').length + JSON.stringify(b.arguments ?? {}).length
				}
			}
		}
		const tr = msg as { toolCallId?: unknown; toolName?: unknown }
		if (typeof tr.toolCallId === 'string') size += tr.toolCallId.length + String(tr.toolName ?? '').length
	} catch {
		/* size estimate only — ignore */
	}
	return size
}

function toAgentMessage(msg: ChatMsg, model: ModelChoice): AgentMessage | null {
	if (!msg.text?.trim()) return null
	if (msg.role === 'user') {
		return {
			role: 'user',
			content: [{ type: 'text', text: msg.text }],
			timestamp: msg.timestamp,
		} as unknown as AgentMessage
	}
	if (msg.role === 'assistant') {
		// Replayed history must satisfy the provider's AssistantMessage shape:
		// pi-ai usage accounting reads `usage.totalTokens`, so a bare
		// role+content object crashes the stream (stopReason "error").
		return {
			role: 'assistant',
			content: [{ type: 'text', text: msg.text }],
			api: 'unknown',
			provider: model.provider || 'unknown',
			model: model.id || 'unknown',
			usage: {
				input: 0,
				output: 0,
				cacheRead: 0,
				cacheWrite: 0,
				totalTokens: 0,
				cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 },
			},
			stopReason: 'stop',
			timestamp: msg.timestamp,
		} as unknown as AgentMessage
	}
	return null
}

/** Persisted thread path → agent transcript (skips empty drafts and tool-only nodes). */
function threadToTranscript(thread: ChatThread, leafId: string | null, model: ModelChoice): AgentMessage[] {
	if (!leafId) return []
	return getPathTo(thread, leafId).flatMap((m) => {
		const msg = toAgentMessage(m, model)
		return msg ? [msg] : []
	})
}

function toLlmText(text: string): Message[] {
	return [{ role: 'user', content: [{ type: 'text', text }], timestamp: Date.now() }]
}

/**
 * Identity of the attached JD: changing the posting PDF changes the ref id or
 * the extraction stamp, so a fingerprint compare catches attaches, replaces,
 * and removals without diffing the (possibly long) extracted text.
 */
const EMPTY_JD_PRINT = '||0'

/**
 * Notice posted when the JD changed since the last request, or null when it
 * did not. Posted as a `user` message so it replays into the LLM transcript
 * (which only carries user/assistant text) and tells the model to re-read the
 * posting instead of tailoring against the stale one. Pure for tests.
 */
export function jdChangeNotice(prevPrint: string, job: Job): string | null {
	const next = jdFingerprint(job)
	if (next === prevPrint) return null
	const had = prevPrint !== EMPTY_JD_PRINT
	const has = next !== EMPTY_JD_PRINT
	const label = jdSourceLabel(job)
	if (!had && has)
		return `${JD_NOTICE_PREFIX}A job description was attached${label ? ` (${label})` : ''}. Earlier help was generic — call read_jd and ground further tailoring in it.`
	if (had && !has)
		return `${JD_NOTICE_PREFIX}The job description was removed. Give only generic help until a new posting is attached.`
	return `${JD_NOTICE_PREFIX}The job description was replaced${label ? ` (${label})` : ''}. Earlier tailoring targeted the old posting — call read_jd and treat earlier JD-specific suggestions as stale.`
}

/**
 * Bound the context window but keep the leading system message(s) intact:
 * they carry the prompt and the tool declarations. Truncate at message
 * boundaries (newest retained) instead of slicing one blob of text
 * mid-message. Truncation is tool-pair safe: a `toolResult` without its
 * preceding assistant `toolCall` is a 400 on OpenAI-compatible APIs
 * ("Messages with role 'tool' must be a response to a preceding message
 * with 'tool_calls'"). Exported pure for tests (no settings knob remains —
 * callers pass the model's derived budget).
 */
export function truncateTranscript(msgs: AgentMessage[], budgetChars: number): AgentMessage[] {
	const isSystem = (m: AgentMessage): boolean => (m as { role?: string }).role === 'system'
	const head = msgs.filter(isSystem)
	// Strip failed assistant turns first so a previous error is never
	// re-sent and can never strand a tool batch mid-sequence.
	const clean = msgs.filter((m) => !isSystem(m) && !isFailedAssistant(m))
	const sizes = clean.map((m) => messageSize(m))
	const total = sizes.reduce((a, b) => a + b, 0)
	if (total <= budgetChars) {
		// Even without truncation the transcript can hold an orphan
		// (e.g. a persisted error stripped above left a dangling
		// toolResult) — sweep it before returning.
		return [...head, ...dropOrphanToolResults(clean)]
	}
	let start = clean.length
	let used = 0
	for (let i = clean.length - 1; i >= 0; i--) {
		const size = sizes[i]
		if (start < clean.length && used + size > budgetChars) break
		start = i
		used += size
		if (used >= budgetChars) break
	}
	// Always keep at least the newest message so a request is never empty.
	if (start >= clean.length && clean.length) start = clean.length - 1
	// Expand backwards past a leading toolResult so the batch's
	// assistant toolCall stays attached (validity beats budget).
	while (start > 0 && isToolResultMessage(clean[start])) start--
	let kept = clean.slice(start)
	// A transcript that starts with toolResults is corrupt — drop the
	// orphans rather than sending an invalid request.
	while (kept.length && isToolResultMessage(kept[0])) kept = kept.slice(1)
	kept = dropOrphanToolResults(kept)
	// Last resort: never send a head-only (or empty) request.
	if (!kept.length && clean.length) {
		const fallback = [...clean].reverse().find((m) => msgRole(m) === 'user')
		kept = fallback ? [fallback] : [clean[clean.length - 1]]
		kept = dropOrphanToolResults(kept)
		if (!kept.length && clean.length) kept = [clean[clean.length - 1]]
	}
	return [...head, ...kept]
}

/**
 * Options for one chat run. They are part of the run key: a different system
 * prompt or reasoning effort is a different run even for the same conversation.
 */
export interface AgentChatOptions {
	systemPrompt?: string
	thinkingLevel?: ThinkingLevel
}

/**
 * Handle to one background chat run, for callers outside any component (the
 * auto-tailoring service starts and awaits runs through this). `send` resolves
 * when the whole run — every tool round — has finished.
 */
export interface AgentRunHandle {
	conversationId: string
	sending: Ref<boolean>
	error: Ref<string | null>
	assistantStreaming: Ref<boolean>
	send: (text: string) => Promise<void>
	stop: () => void
}

/**
 * A run owns everything one streaming turn needs: its conversation binding, the
 * reactive state the panel projects, the Agent instance, display-flush timers,
 * and the run methods. Runs live in the module registry below, created inside
 * detached effect scopes, so unmounting a panel neither stops nor forgets them.
 */
interface AgentRun {
	conversationId: string
	conversation: Conversation
	key: string
	sending: Ref<boolean>
	draftId: Ref<string | null>
	error: Ref<string | null>
	lastUsage: Ref<TurnUsage | null>
	assistantStreaming: Ref<boolean>
	send: (text: string) => Promise<void>
	stop: () => void
	retry: () => Promise<void>
	regenerate: (assistantId: string) => Promise<void>
	resendEdited: (userId: string, text: string) => Promise<void>
	dispose: () => void
}

/**
 * Module-level run registry, keyed by conversation + model + reasoning effort +
 * system prompt. The same conversation projected in two places shares one run;
 * different conversations run independently.
 */
const agentRuns = new Map<string, AgentRun>()

function agentRunKey(conversationId: string, model: ModelChoice, opts: AgentChatOptions): string {
	return `${conversationId}|${model.provider}/${model.id}|${opts.thinkingLevel ?? 'off'}|${opts.systemPrompt ?? ''}`
}

/**
 * Build one run inside a DETACHED effect scope. Scope-bound computeds and
 * watchers keep working after the component that first asked for the run
 * unmounts — that is what lets a stream finish in the background and keeps its
 * display-flush timer alive. The run is bound to ONE conversation at creation:
 * `job.activeConversationId` may move to another session while it streams, but
 * every read and write below keeps targeting the conversation it was started
 * for.
 */
function createAgentRun(
	job: Job,
	master: MasterResume,
	mutate: JobMutations,
	model: ModelChoice,
	opts: AgentChatOptions,
	conversation: Conversation,
	key: string,
	scope: EffectScope,
): AgentRun {
	const sending = ref(false)
	const draftId = ref<string | null>(null)
	const error = ref<string | null>(null)
	const lastUsage = ref<TurnUsage | null>(null)
	/**
	 * True while an assistant turn is actively streaming content — set on the
	 * first update carrying text, reasoning, or tool calls, cleared at
	 * message_end. Deliberately NOT set on message_start: thinking models open
	 * the stream long before the first token arrives. The panel shows the
	 * typing dots when `sending` but no turn is streaming content — before the
	 * first token and in the gap after tool results come back, while the
	 * follow-up turn is pending.
	 */
	const assistantStreaming = ref(false)

	/**
	 * LLM output hits the panel through one reactive write per streamed chunk,
	 * and every write re-renders markdown — far too often for long replies.
	 * Within each interval only the latest cumulative partial is kept and the
	 * turn is written once, so the UI updates at most ~10x/sec; turn end,
	 * stop, and run end flush synchronously so nothing is lost or delayed.
	 */
	const TEXT_FLUSH_MS = 100
	let displayFlushTimer: ReturnType<typeof setTimeout> | null = null
	let pendingText: { turnId: string; text: string } | null = null
	let pendingReasoning: { turnId: string; reasoning: string } | null = null

	function flushPendingDisplay(): void {
		if (displayFlushTimer !== null) {
			clearTimeout(displayFlushTimer)
			displayFlushTimer = null
		}
		if (pendingText) {
			const node = conversation.thread.messages[pendingText.turnId]
			if (node && node.role === 'assistant' && pendingText.text) node.text = pendingText.text
			pendingText = null
		}
		if (pendingReasoning) {
			const node = conversation.thread.messages[pendingReasoning.turnId]
			if (node && node.role === 'assistant' && pendingReasoning.reasoning.trim())
				node.reasoning = truncateDisplay(pendingReasoning.reasoning, REASONING_DISPLAY_CHARS)
			pendingReasoning = null
		}
	}

	function scheduleDisplayFlush(): void {
		if (displayFlushTimer !== null) return
		displayFlushTimer = setTimeout(() => {
			displayFlushTimer = null
			flushPendingDisplay()
		}, TEXT_FLUSH_MS)
	}

	const basePrompt = computed(() => resolveSystemPrompt(opts.systemPrompt?.trim() || loadAgentSettings().systemPrompt))
	// History budget comes from the pi-ai SDK's per-model context window
	// (tokens → chars). A model switch lands in a different run, so this budget
	// always matches the run's model.
	const contextChars = contextCharsFor(model.provider, model.id)

	const activeLeafId = computed(() => getDefaultLeaf(conversation.thread))

	const buildSystemPrompt = (): string => composeSystemPrompt(basePrompt.value, job, master)

	// The assistant node of the current turn being streamed. A run produces
	// one node per assistant turn (wisp-pro parity: a new message per tool
	// round); chunks of a turn arrive as cumulative partials and REPLACE
	// that turn's text, so no cross-turn merging is ever needed.
	let runTurnId: string | null = null

	const agent = new Agent({
		initialState: {
			systemPrompt: buildSystemPrompt(),
			model: resolveModel(model.provider, model.id) ?? undefined,
			// Reasoning effort the loop forwards as `reasoning` on every
			// request, including post-tool follow-ups.
			thinkingLevel: opts.thinkingLevel ?? 'off',
			tools: agentToolsFor(job, master, mutate),
			messages: threadToTranscript(conversation.thread, getDefaultLeaf(conversation.thread), model),
		},
		streamFn,
		// opencode providers require an `x-opencode-session` routing header;
		// pi-ai derives it from `sessionId`, so bind it to this run's
		// conversation (a run never switches sessions).
		sessionId: conversation.id,
		getApiKey: async (provider: string) => (await getApiKey(provider)) ?? undefined,
		convertToLlm: (msgs: AgentMessage[]) =>
			msgs.flatMap((m) => {
				const role = (m as { role?: string }).role
				// Failed turns must never reach the provider: an `error`/`aborted`
				// assistant has no valid wire form and re-sending it poisons the
				// next request after a failure.
				if (role === 'assistant' && isFailedAssistant(m)) return []
				// System carries the prompt plus tool declarations — dropping
				// it sends requests with no tools attached.
				if (role === 'user' || role === 'assistant' || role === 'toolResult' || role === 'system') {
					return [m as Message]
				}
				return []
			}),
		transformContext: async (msgs: AgentMessage[]) => truncateTranscript(msgs, contextChars),
	})

	/** Refresh the leading system message so JD/title/summary edits land on the next request. */
	function refreshSystemPrompt(): void {
		const next = buildSystemPrompt()
		const current = agent.state.messages
		if (!current.length || (current[0] as { role?: string }).role !== 'system') return
		const [head, ...tail] = current
		const headMsg = head as { content?: unknown; [k: string]: unknown }
		if (headMsg.content === next) return
		agent.state.messages = [{ ...head, content: next } as AgentMessage, ...tail]
	}

	// The posting a request was last grounded in. Refreshing the system prompt
	// is not enough on its own: earlier turns carry the old JD in their tool
	// results, so without an explicit event the model keeps tailoring against
	// the stale posting.
	let lastJdPrint = jdFingerprint(job)

	/**
	 * Post a JD attach/replace/remove notice when the posting changed since
	 * the last request — into the persisted thread (future replays) and the
	 * live transcript (this run). No-op otherwise.
	 */
	function injectJdNoticeIfChanged(): void {
		const notice = jdChangeNotice(lastJdPrint, job)
		lastJdPrint = jdFingerprint(job)
		if (!notice) return
		pushMessage(
			conversation,
			{ id: uid(), role: 'user', text: notice, timestamp: Date.now() },
			getDefaultLeaf(conversation.thread),
		)
		agent.state.messages = [
			...agent.state.messages,
			{ role: 'user', content: [{ type: 'text', text: notice }], timestamp: Date.now() } as AgentMessage,
		]
	}

	/** Replay a persisted branch into the live transcript (keeps the system head). */
	function syncTranscript(thread: ChatThread, leafId: string | null): void {
		const current = agent.state.messages
		const head = current.length && (current[0] as { role?: string }).role === 'system' ? [current[0]] : []
		agent.state.messages = [...head, ...threadToTranscript(thread, leafId, model)]
	}

	// Branch navigation (sibling cycling, clear) edits this conversation's
	// persisted thread outside the run — replay it when idle so the next request
	// sees the selected branch instead of a stale transcript. Only this run's
	// own conversation is watched: switching the job's active conversation must
	// never pull a background run's transcript elsewhere.
	watch(activeLeafId, (leaf) => {
		agent.sessionId = conversation.id
		// A new branch means new accounting: drop the reported number so the
		// panel falls back to estimating the selected branch's transcript.
		lastUsage.value = null
		if (!sending.value) syncTranscript(conversation.thread, leaf)
	})

	const unsubscribe = agent.subscribe((event) => {
		// Only assistant turns belong in the draft nodes: the loop also
		// emits message_start/message_end for the echoed user message (and
		// tool results), which must neither create turns nor release the
		// run — the run is released once the whole run ends.
		const thread = conversation.thread
		/** The turn node chunks and tool activity belong to. */
		const currentTurn = (): ChatMsg | undefined => {
			const id = runTurnId ?? draftId.value
			const node = id ? thread.messages[id] : undefined
			return node && node.role === 'assistant' ? node : undefined
		}
		// Tool activity is recorded on the requesting turn (wisp-pro parity:
		// tool calls ride on the assistant message): the bubble shows each
		// call collapsed with its result, followed by the next turn's text.
		if (event.type === 'tool_execution_start') {
			const turn = currentTurn()
			if (turn) {
				const calls = turn.toolCalls ?? (turn.toolCalls = [])
				markToolRunning(calls, event.toolCallId, event.toolName, summarizeToolArgs(event.args))
			}
			return
		}
		if (event.type === 'tool_execution_end') {
			const turn = currentTurn()
			if (turn) {
				const calls = turn.toolCalls ?? (turn.toolCalls = [])
				const display = toolResultDisplay(event.result)
				const found = calls.find((c) => c.id === event.toolCallId)
				if (found) {
					found.status = 'done'
					if (display.text !== undefined) found.result = display.text
					if (display.isError === true || event.isError === true) found.isError = true
				} else {
					calls.push({
						id: event.toolCallId,
						name: event.toolName,
						status: 'done',
						...(display.text !== undefined ? { result: display.text } : null),
						...(display.isError === true || event.isError === true ? { isError: true } : null),
					})
				}
			}
			return
		}
		const role = (event as { message?: { role?: string } }).message?.role
		if (event.type === 'message_start') {
			// Every assistant turn starts here (exactly one start per turn).
			// Chain a fresh node past a turn that already has content; reuse
			// the eagerly created first draft while it is still empty.
			// (Also fires for the echoed user message / tool results.)
			// NOTE: assistantStreaming stays false here on purpose — the stream
			// opening is not content. The flag flips on the first update that
			// carries text, reasoning, or tool calls (see below).
			if (role !== 'assistant' || !draftId.value) return
			const turn = currentTurn()
			if (!turn) {
				runTurnId = draftId.value
				return
			}
			if (turn.text || turn.reasoning || turn.toolCalls?.length) {
				const nextId = uid()
				pushMessage(
					conversation,
					{ id: nextId, role: 'assistant', text: '', timestamp: Date.now() },
					getDefaultLeaf(thread),
				)
				runTurnId = nextId
			}
		} else if (event.type === 'message_update' || event.type === 'message_end') {
			// The loop also emits these for the echoed user message and for
			// tool results — only assistant turns belong in the draft nodes.
			if (role !== 'assistant') return
			if (event.type === 'message_end') {
				assistantStreaming.value = false
				const raw = (event.message as { usage?: Partial<Record<keyof TurnUsage, unknown>> } | undefined)?.usage
				const input = typeof raw?.input === 'number' && Number.isFinite(raw.input) ? raw.input : undefined
				if (input !== undefined) {
					const num = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? v : 0)
					lastUsage.value = {
						input,
						output: num(raw?.output),
						cacheRead: num(raw?.cacheRead),
						cacheWrite: num(raw?.cacheWrite),
						totalTokens: num(raw?.totalTokens),
					}
				}
				// A finished turn shows its full text immediately — never leave
				// the last interval's worth of output behind the timer.
				flushPendingDisplay()
			}
			const turn = currentTurn()
			if (!turn) return
			// Partials of one turn are cumulative: the latest one wins. Queue
			// display writes so rapid chunks collapse into one interval flush
			// instead of one markdown re-render per chunk.
			const turnId = runTurnId ?? draftId.value ?? ''
			const text = agentText(event.message)
			if (text) {
				pendingText = { turnId, text }
				scheduleDisplayFlush()
			}
			const reasoning = agentReasoning(event.message)
			if (reasoning.trim()) {
				pendingReasoning = { turnId, reasoning }
				scheduleDisplayFlush()
			}
			// Tool calls draft before they execute: surface a Preparing card
			// from the streamed partials so argument drafting never looks stalled.
			syncDraftingCalls(turn.toolCalls ?? (turn.toolCalls = []), draftingPartials(event.message))
			if (event.type === 'message_update' && (text || reasoning.trim() || (turn.toolCalls?.length ?? 0) > 0)) {
				// First actual content token — not the stream opening.
				assistantStreaming.value = true
			}
		} else if (event.type === 'agent_end') {
			const id = draftId.value
			// Surface the provider's own error (any backend) instead of
			// failing silently with an emptied bubble.
			const failed = event.messages.find((m) => (m as { stopReason?: string }).stopReason === 'error') as
				{ errorMessage?: unknown } | undefined
			if (failed && typeof failed.errorMessage === 'string' && failed.errorMessage) {
				error.value = failed.errorMessage
			}
			// Don't persist an empty trailing turn: it pollutes the thread and
			// its replays. Partial streamed text (or a written error) stays,
			// as does a turn that ran tools — its cards stay visible.
			// Earlier turns always have content (a new node only chains past
			// a non-empty one), so only the last turn can be dropped.
			// Flush first: the drop check must see the turn's final text.
			flushPendingDisplay()
			const lastId = runTurnId ?? id
			const last = lastId ? thread.messages[lastId] : undefined
			if (
				last &&
				last.role === 'assistant' &&
				!last.text.trim() &&
				!last.reasoning?.trim() &&
				!last.toolCalls?.length
			) {
				removeMessage(thread, lastId as string)
			}
			touchConversation(conversation)
			draftId.value = null
			runTurnId = null
			sending.value = false
			assistantStreaming.value = false
		}
	})

	function ensureConfigured(): boolean {
		if (!model.provider || !model.id) {
			error.value = 'No model configured. Open Agent settings to choose one.'
			return false
		}
		return true
	}

	async function send(text: string): Promise<void> {
		if (!text.trim() || sending.value) return
		error.value = null
		if (!ensureConfigured()) return
		const key = await getApiKey(model.provider)
		if (!key) {
			error.value = `No API key for ${model.provider}. Open Agent settings to add one.`
			return
		}
		if (!resolveModel(model.provider, model.id)) {
			error.value = `Model ${model.provider}/${model.id} not found in the pi-ai catalog.`
			return
		}
		refreshSystemPrompt()
		injectJdNoticeIfChanged()
		sending.value = true
		assistantStreaming.value = false
		const now = Date.now()
		const thread = conversation.thread
		pushMessage(conversation, { id: uid(), role: 'user', text, timestamp: now }, getDefaultLeaf(thread))
		const assistantId = uid()
		pushMessage(conversation, { id: assistantId, role: 'assistant', text: '', timestamp: now }, getDefaultLeaf(thread))
		draftId.value = assistantId
		runTurnId = assistantId
		try {
			await agent.prompt(toLlmText(text) as unknown as AgentMessage)
		} catch (e) {
			// Flush first so already-streamed partials stay visible.
			flushPendingDisplay()
			const message = `Request failed: ${e instanceof Error ? e.message : String(e)}`
			const draft = thread.messages[assistantId]
			// Keep already-streamed partial text; only a still-empty draft
			// becomes the error note so the failure stays visible in-thread.
			if (draft && !draft.text.trim()) draft.text = message
			else error.value = message
			draftId.value = null
			runTurnId = null
			sending.value = false
			assistantStreaming.value = false
		}
	}

	async function retry(): Promise<void> {
		const thread = conversation.thread
		const leaf = getDefaultLeaf(thread)
		if (!leaf || sending.value) return
		const lastUser = [...getPathTo(thread, leaf)].reverse().find((m) => m.role === 'user')
		if (!lastUser) return
		// Branch at the run start so a multi-turn run (chained assistant
		// nodes) is superseded whole instead of mid-chain. Single-turn runs
		// are unchanged: the run start IS the leaf.
		const parent = getParent(thread, runStartId(thread, leaf))
		await runTurn(parent ?? null, lastUser.text)
	}

	/**
	 * Regenerate the reply to one assistant bubble (wisp-pro parity): a new
	 * sibling is added under the same parent and re-run with the nearest
	 * preceding user text. Falls back to the default-leaf retry when the id
	 * is unknown.
	 */
	async function regenerate(assistantId: string): Promise<void> {
		const thread = conversation.thread
		const target = thread.messages[assistantId]
		if (!target || sending.value) return
		if (target.role !== 'assistant') return
		// Any turn of a run regenerates the whole run (sibling of its first
		// turn); the id may come from a grouped bubble's later turn.
		const parent = getParent(thread, runStartId(thread, assistantId))
		const path = [...getPathTo(thread, assistantId)].reverse()
		const userText = path.find((m) => m.role === 'user')?.text
		if (!userText) return
		await runTurn(parent ?? null, userText)
	}

	/**
	 * Edit-and-resend (derive): the edited user text becomes a NEW sibling
	 * branch (the original subtree is kept) and is sent immediately.
	 */
	async function resendEdited(userId: string, text: string): Promise<void> {
		const thread = conversation.thread
		const clean = text.trim()
		if (!clean || !thread.messages[userId] || sending.value) return
		const parent = getParent(thread, userId)
		await runTurn(parent ?? null, clean, { id: uid(), text: clean })
	}

	/** Shared turn runner: sync to the parent branch, append a fresh assistant
	 * draft (plus a new user node for derives), and prompt. Used by
	 * retry/regenerate/resendEdited. */
	async function runTurn(
		parent: string | null,
		userText: string,
		newUser?: { id: string; text: string },
	): Promise<void> {
		const thread = conversation.thread
		error.value = null
		if (!ensureConfigured()) return
		refreshSystemPrompt()
		// Replay the parent branch so the new turn doesn't inherit a
		// superseded assistant/tool transcript.
		syncTranscript(thread, parent)
		// Past the sync so the notice reaches this run even when the replay
		// path predates it (the thread copy keeps it for future replays).
		injectJdNoticeIfChanged()
		sending.value = true
		assistantStreaming.value = false
		const draftParent = newUser ? newUser.id : parent
		if (newUser) {
			pushMessage(conversation, { id: newUser.id, role: 'user', text: newUser.text, timestamp: Date.now() }, parent)
		}
		const assistantId = uid()
		pushMessage(conversation, { id: assistantId, role: 'assistant', text: '', timestamp: Date.now() }, draftParent)
		draftId.value = assistantId
		runTurnId = assistantId
		try {
			await agent.prompt(toLlmText(userText) as unknown as AgentMessage)
		} catch (e) {
			// Flush first so already-streamed partials stay visible.
			flushPendingDisplay()
			const message = `Request failed: ${e instanceof Error ? e.message : String(e)}`
			const draft = thread.messages[assistantId]
			if (draft && !draft.text.trim()) draft.text = message
			else error.value = message
			draftId.value = null
			runTurnId = null
			sending.value = false
			assistantStreaming.value = false
		}
	}

	function stop(): void {
		agent.abort()
		// Show everything streamed so far instead of leaving the last
		// interval's output behind the timer.
		flushPendingDisplay()
		sending.value = false
		assistantStreaming.value = false
	}

	/**
	 * Detach this run for good: stop reacting to the agent, abort an in-flight
	 * request, drop the display-flush timer, and stop the detached scope that
	 * owns the run's computeds/watcher. Only the test reset calls this.
	 */
	function dispose(): void {
		unsubscribe()
		agent.abort()
		if (displayFlushTimer !== null) clearTimeout(displayFlushTimer)
		displayFlushTimer = null
		pendingText = null
		pendingReasoning = null
		scope.stop()
	}

	return {
		conversationId: conversation.id,
		conversation,
		key,
		sending,
		draftId,
		error,
		lastUsage,
		assistantStreaming,
		send,
		stop,
		retry,
		regenerate,
		resendEdited,
		dispose,
	}
}

/**
 * Resolve (or create) the run for one conversation. Runs are keyed by the
 * conversation they were created for plus the model/options that shape their
 * Agent, so repeated projections of the same conversation reuse the same run
 * and a new conversation gets its own.
 */
function runForConversation(
	job: Job,
	master: MasterResume,
	mutate: JobMutations,
	model: ModelChoice,
	opts: AgentChatOptions,
	conversation: Conversation,
): AgentRun {
	const key = agentRunKey(conversation.id, model, opts)
	const existing = agentRuns.get(key)
	if (existing) return existing
	const scope = effectScope(true)
	try {
		const run = scope.run(() => createAgentRun(job, master, mutate, model, opts, conversation, key, scope))
		if (!run) throw new Error('Failed to create agent run')
		agentRuns.set(key, run)
		return run
	} catch (error) {
		scope.stop()
		throw error
	}
}

/**
 * Vue projection of the module-level runs. The panel can unmount at any time
 * (pane/tab switch) while a run keeps streaming; when it comes back, the same
 * run is projected again. `messages`/`siblingInfo`/`estimatedInputTokens`
 * follow the job's currently active conversation, while the per-run state
 * (`sending`, `error`, `draftId`, `lastUsage`, `assistantStreaming`) is a
 * computed ref onto that conversation's run — computed refs (not bare refs) so
 * a conversation switch re-targets them without a remount and `.value` still
 * works in templates.
 */
export function useAgentChat(
	job: Job,
	master: MasterResume,
	mutate: JobMutations,
	model: ModelChoice = DEFAULT_MODEL,
	opts: AgentChatOptions = {},
) {
	const conversation = computed(() => activeConversation(job.conversations, job.activeConversationId))
	// Run lookup is lazy (the panel's first template read creates it) and
	// re-targets when the job's active conversation changes.
	const run = computed(() => runForConversation(job, master, mutate, model, opts, conversation.value))

	const activeLeafId = computed(() => getDefaultLeaf(conversation.value.thread))
	const messages = computed(() => (activeLeafId.value ? getPathTo(conversation.value.thread, activeLeafId.value) : []))
	const siblingInfo = computed(() => {
		const leaf = activeLeafId.value
		if (!leaf) return null
		const parent = getParent(conversation.value.thread, leaf)
		if (!parent) return null
		const siblings = getChildren(conversation.value.thread, parent)
		return { index: siblings.indexOf(leaf), total: siblings.length }
	})

	const basePrompt = computed(() => resolveSystemPrompt(opts.systemPrompt?.trim() || loadAgentSettings().systemPrompt))

	/**
	 * Rough input-token estimate for the live transcript (chars/4), shown
	 * until the API reports real usage. Includes the system prompt plus the
	 * visible branch's text, reasoning, and tool args/results.
	 */
	const estimatedInputTokens = computed(() => {
		let chars = composeSystemPrompt(basePrompt.value, job, master).length
		for (const msg of messages.value) {
			chars += msg.text.length + (msg.reasoning?.length ?? 0)
			for (const call of msg.toolCalls ?? []) {
				chars += (call.args?.length ?? 0) + (call.result?.length ?? 0)
			}
		}
		return Math.max(1, Math.ceil(chars / CHARS_PER_TOKEN))
	})

	const sending = computed(() => run.value.sending.value)
	const assistantStreaming = computed(() => run.value.assistantStreaming.value)
	const error = computed(() => run.value.error.value)
	const draftId = computed(() => run.value.draftId.value)
	const lastUsage = computed(() => run.value.lastUsage.value)

	// Methods act through the run for whichever conversation is active when the
	// call is made; an earlier run on another conversation keeps running.
	const send = (text: string): Promise<void> => run.value.send(text)
	const stop = (): void => run.value.stop()
	const retry = (): Promise<void> => run.value.retry()
	const regenerate = (assistantId: string): Promise<void> => run.value.regenerate(assistantId)
	const resendEdited = (userId: string, text: string): Promise<void> => run.value.resendEdited(userId, text)

	return {
		messages,
		sending,
		assistantStreaming,
		error,
		draftId,
		lastUsage,
		estimatedInputTokens,
		siblingInfo,
		send,
		stop,
		retry,
		regenerate,
		resendEdited,
	}
}

/**
 * Start and await a chat run from outside any component (e.g. the
 * auto-tailoring service). The handle exposes the live run refs plus
 * `send`/`stop`; `send` resolves when the whole run (all tool rounds) finishes.
 * A null/unknown conversation id falls back to the job's active conversation,
 * and repeated calls for the same conversation + model + options reuse the
 * same run — so an external caller and a mounted panel share one run.
 */
export function getAgentRun(
	job: Job,
	master: MasterResume,
	mutate: JobMutations,
	model: ModelChoice,
	opts: AgentChatOptions,
	conversationId: string | null,
): AgentRunHandle {
	const conversation = activeConversation(job.conversations, conversationId)
	const run = runForConversation(job, master, mutate, model, opts, conversation)
	return {
		conversationId: run.conversationId,
		sending: run.sending,
		error: run.error,
		assistantStreaming: run.assistantStreaming,
		send: run.send,
		stop: run.stop,
	}
}

/**
 * Test isolation: clear the registry, aborting in-flight runs and stopping
 * their detached scopes (which would otherwise outlive every test).
 */
export function __resetAgentRunsForTests(): void {
	for (const run of agentRuns.values()) {
		try {
			run.dispose()
		} catch {
			/* a failed abort must not block the rest of the reset */
		}
	}
	agentRuns.clear()
}
