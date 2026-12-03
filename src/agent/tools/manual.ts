import { Type } from '@earendil-works/pi-ai'
import type { AgentTool } from '@earendil-works/pi-agent-core'
import { MANUALS, getManual } from '../manuals'
import { err, ok } from './types'

/** Read-only access to the full Mira manuals bundled with the app. */
export function manualTools() {
	const readManual: AgentTool = {
		name: 'read_manual',
		label: 'Read manual',
		description:
			'Read one Mira manual by exact name for its full guidance. Check dynamically when the trigger matches: app-behavior questions, cover-letter drafting, brainstorming with no ideas, student-style pitfalls, or prose that sounds AI-generated. Names and triggers are listed in the system prompt.',
		parameters: Type.Object({ name: Type.String() }),
		execute: async (_id, params) => {
			const p = params as { name: string }
			if (typeof p.name !== 'string' || !p.name.trim()) {
				return err(`Manual name is required. Available: ${MANUALS.map((m) => m.name).join(', ')}.`)
			}
			const manual = getManual(p.name)
			if (!manual) {
				return err(`Unknown manual "${p.name}". Available: ${MANUALS.map((m) => m.name).join(', ')}.`)
			}
			return ok(
				JSON.stringify({
					name: manual.name,
					description: manual.description,
					chars: manual.chars,
					body: manual.body,
				}),
				{ manual: manual.name },
			)
		},
	}

	return { readManual }
}
