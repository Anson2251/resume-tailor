import { Type } from '@earendil-works/pi-ai'
import type { AgentTool } from '@earendil-works/pi-agent-core'
import { JD_CONTEXT_CHARS, truncate } from '../context'
import { ok, type ToolContext } from './types'

/** Read-only access to the job description attached to the active profile. */
export function jdTools({ job }: ToolContext) {
	const readJd: AgentTool = {
		name: 'read_jd',
		label: 'Read job description',
		description:
			'Read the attached job description for the active job. Returns attached:false when no JD has been attached or pasted yet.',
		parameters: Type.Object({}),
		execute: async () => {
			const text = (job.jobDescription || '').trim()
			if (!text) {
				if (job.kind === 'master') {
					return ok(
						JSON.stringify({
							attached: false,
							hint: 'Master holds no JD by design. Ask the user to switch to a job profile (or create one) and add the posting there.',
						}),
						{ attached: false },
					)
				}
				return ok(
					JSON.stringify({
						attached: false,
						hint: 'No JD attached. Ask the user to attach or paste the posting in the JD pane; give only generic advice until then.',
					}),
					{ attached: false },
				)
			}
			return ok(
				JSON.stringify({
					attached: true,
					company: job.company || null,
					role: job.jobTitleTarget || null,
					sourceKind: job.jdSource?.sourceKind ?? null,
					filename: job.jdSource?.filename ?? null,
					pageCount: job.jdSource?.sourceKind === 'pdf' ? (job.jdSource?.pageCount ?? null) : null,
					chars: text.length,
					text: truncate(text, JD_CONTEXT_CHARS),
				}),
				{ attached: true },
			)
		},
	}

	return { readJd }
}
