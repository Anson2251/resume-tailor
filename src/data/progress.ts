import type { Job } from './types'

/**
 * Tailoring progress (0.3.0 §6). Stages are derived per render; only stage 2
 * (`analyzed`) and stage 5 (`ready`) are persisted flags, both explicit
 * declarations — never inferred signals. Master profiles have no workflow.
 */

export type TailoringStageId = 'jd' | 'analyzed' | 'tailored' | 'letter' | 'ready'

export interface TailoringStage {
	id: TailoringStageId
	label: string
	/** Short human caption for the row (who marked it, how many edits, …). */
	detail: string
	done: boolean
}

export interface TailoringProgress {
	/** False on Master: it has no JD and no tailoring workflow. */
	applies: boolean
	stages: TailoringStage[]
	done: number
	total: number
	/** Stages 1–4 green: only the explicit "Mark ready" step is left. */
	canSettle: boolean
	/** One-line summary embedded in Mira's job context. */
	summary: string
}

const plural = (count: number, one: string, many: string): string => `${count} ${count === 1 ? one : many}`

export function tailoringProgress(job: Job): TailoringProgress {
	const jd = !!job.jobDescription?.trim()
	const analyzed = job.workflow?.analyzed === true
	const analyzedBy = analyzed ? (job.workflow?.analyzedBy ?? null) : null
	const overrides = Object.keys(job.overrides || {}).length
	const tailored = overrides > 0
	const letter = !!job.letter?.body?.trim()
	const ready = job.workflow?.ready === true

	const stages: TailoringStage[] = [
		{
			id: 'jd',
			label: 'Import JD',
			detail: jd ? 'posting attached' : 'attach or paste the posting',
			done: jd,
		},
		{
			id: 'analyzed',
			label: 'Analyze',
			detail: analyzed ? (analyzedBy === 'mira' ? 'marked by Mira' : 'marked by you') : 'map the gaps with Mira',
			done: analyzed,
		},
		{
			id: 'tailored',
			label: 'Tailor',
			detail: tailored ? `${plural(overrides, 'edit', 'edits')} made` : 'no edits yet',
			done: tailored,
		},
		{
			id: 'letter',
			label: 'Cover letter',
			detail: letter ? 'drafted' : 'not drafted',
			done: letter,
		},
		{
			id: 'ready',
			label: 'Done',
			detail: ready ? 'ready to export' : 'not ready',
			done: ready,
		},
	]

	const done = stages.filter((stage) => stage.done).length
	const summary = `Tailoring: ${[
		jd ? 'JD attached' : 'no JD',
		analyzed ? (analyzedBy === 'mira' ? 'analyzed by Mira' : 'analyzed by you') : 'not analyzed',
		tailored ? plural(overrides, 'override', 'overrides') : 'no edits',
		letter ? 'letter drafted' : 'no letter',
		ready ? 'ready' : 'not ready',
	].join(' · ')}`

	return {
		applies: job.kind === 'job',
		stages,
		done,
		total: stages.length,
		canSettle: stages.slice(0, 4).every((stage) => stage.done),
		summary,
	}
}
