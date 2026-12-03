import type { AgentTool } from '@earendil-works/pi-agent-core'
import type { Job, MasterResume } from '../../data/types'
import { jdTools } from './jd'
import { letterTools } from './letter'
import { manualTools } from './manual'
import { notesTools } from './notes'
import { resumeTools } from './resume'
import { workflowTools } from './workflow'
import type { JobMutations } from './types'

/**
 * Job-scoped tools. Reads are grounded in the resolved preview + attached JD;
 * writes validate ids/fields first and return before/after diffs so the UI
 * preview/finetune loop stays visible. A mass-hide (hiding more than half a
 * section) awaits the UI confirm dialog via `mutate.confirmHide` before
 * mutating — the tool pauses mid-execution until the user answers.
 */
export function agentToolsFor(job: Job, master: MasterResume, mutate: JobMutations): AgentTool[] {
	const ctx: { job: Job; master: MasterResume; mutate: JobMutations } = { job, master, mutate }
	const resume = resumeTools(ctx)
	const jd = jdTools(ctx)
	const manual = manualTools()
	const notes = notesTools(ctx)
	const letter = letterTools(ctx)
	const workflow = workflowTools(ctx)

	// Order matches the pre-split tools array exactly — it is part of the prompt contract.
	return [
		resume.readResume,
		jd.readJd,
		manual.readManual,
		notes.listNotes,
		notes.readNote,
		notes.searchNotes,
		notes.saveNote,
		notes.patchNote,
		notes.deleteNote,
		resume.rewriteField,
		resume.addExperienceItem,
		resume.addProjectItem,
		letter.updateTitle,
		letter.updateSummary,
		letter.updateCoverLetter,
		letter.updateLetterField,
		resume.setVisibility,
		workflow.markAnalyzed,
	]
}
