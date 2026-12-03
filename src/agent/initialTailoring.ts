import { reactive } from 'vue'
import { jobMutations, useWorkspace } from '../data/useWorkspace'
import type { Job } from '../data/types'
import { loadAgentSettings } from './agentSettings'
import { blankConversation } from './conversations'
import { getApiKey } from './keyring'
import { DEFAULT_MODEL, findModelChoice, resolveThinkingLevel } from './models'
import { getAgentRun } from './useAgentChat'

/**
 * Unattended first tailoring pass (0.3.0 §6). Started right after a job is
 * created with a JD; memory-only (a reload does not resume a half-finished
 * run). The Agent pane projects `running` as a progress panel and restores the
 * normal chat as soon as the run ends.
 */

export type InitialTailoringStatus = 'idle' | 'running' | 'done' | 'error'

export interface InitialTailoringState {
	status: InitialTailoringStatus
	error: string | null
}

const IDLE: InitialTailoringState = { status: 'idle', error: null }
const states = reactive(new Map<string, InitialTailoringState>())

export function initialTailoringState(jobId: string): InitialTailoringState {
	return states.get(jobId) ?? IDLE
}

/** Reads as the user's own request, since it lands in the saved conversation. */
export const INITIAL_TAILORING_PROMPT = [
	'Run my first tailoring pass for this job: read the posting, map my gaps, make the strongest honest edits you can, and draft the cover letter.',
	'Call mark_analyzed once the gap map is done. Ask me only if you need a fact that is not in my resume; never invent anything, and do not mass-hide items.',
].join(' ')

/** A job always chats in a conversation; create the blank one if needed. */
function ensureJobConversation(job: Job): string {
	if (job.activeConversationId && job.conversations.some((c) => c.id === job.activeConversationId))
		return job.activeConversationId
	const conversation = blankConversation()
	job.conversations.push(conversation)
	job.activeConversationId = conversation.id
	return conversation.id
}

/** Test seam: inject the run starter and master so no provider is required. */
export interface InitialTailoringDeps {
	getRun?: typeof getAgentRun
	master?: Parameters<typeof getAgentRun>[1]
}

/** Best-effort start: no provider/model/key, Master, or no JD simply does nothing. */
export async function startInitialTailoring(job: Job, deps: InitialTailoringDeps = {}): Promise<boolean> {
	if (job.kind !== 'job') return false
	const existing = states.get(job.id)
	if (existing?.status === 'running' || existing?.status === 'done') return false
	if (!job.jobDescription?.trim()) return false

	const settings = loadAgentSettings()
	const getRun = deps.getRun ?? getAgentRun
	let apiKey: string | null = null
	if (!deps.getRun) {
		if (!settings.provider || !settings.modelId) return false
		apiKey = await getApiKey(settings.provider).catch(() => null)
		if (!apiKey) return false
	}

	const conversationId = ensureJobConversation(job)
	states.set(job.id, { status: 'running', error: null })
	try {
		const { workspace } = useWorkspace()
		const master = deps.master ?? workspace.master
		const mutate = {
			...jobMutations(job, master),
			// Unattended: mass-hides need a dialog nobody is watching for.
			confirmHide: async () => false,
		}
		const run = getRun(
			job,
			master,
			mutate,
			findModelChoice(settings.provider, settings.modelId) ?? DEFAULT_MODEL,
			{
				systemPrompt: settings.systemPrompt,
				thinkingLevel: resolveThinkingLevel(settings.provider, settings.modelId, settings.thinkingLevel),
			},
			conversationId,
		)
		// The caller only needs to know the run started; it keeps going in the
		// background and the pane projects the status.
		void run
			.send(INITIAL_TAILORING_PROMPT)
			.then(() => {
				const error = run.error.value
				states.set(job.id, { status: error ? 'error' : 'done', error })
			})
			.catch((error: unknown) => {
				states.set(job.id, {
					status: 'error',
					error: error instanceof Error ? error.message : String(error),
				})
			})
		return true
	} catch (error) {
		states.set(job.id, {
			status: 'error',
			error: error instanceof Error ? error.message : String(error),
		})
		return false
	}
}

/** Test seam: forget every per-job run status. */
export function __resetInitialTailoringForTests(): void {
	states.clear()
}
