import { Type } from '@earendil-works/pi-ai'
import type { AgentTool } from '@earendil-works/pi-agent-core'
import { err, ok, type ToolContext } from './types'

/**
 * Workflow declarations Mira may set. `mark_analyzed` is the only write; the
 * "ready" flag is reserved for the user's explicit action.
 */
export function workflowTools({ job, mutate }: ToolContext) {
	const markAnalyzed: AgentTool = {
		name: 'mark_analyzed',
		label: 'Mark analyzed',
		description:
			'Record that the gaps analysis for this job is done, so the tailoring checklist shows step 2 as complete. Call it only after you have actually delivered the analysis in this conversation (requirements evidenced, wording worth mirroring, genuine gaps). Never call it before analyzing, and never use it to claim work the user has not seen.',
		parameters: Type.Object({}),
		execute: async () => {
			if (job.kind === 'master') {
				return err('Master has no tailoring workflow — switch to a job profile and analyze there.')
			}
			mutate.markAnalyzed('mira')
			return ok(JSON.stringify({ analyzed: true, analyzedBy: 'mira' }), { analyzed: true })
		},
	}

	return { markAnalyzed }
}
