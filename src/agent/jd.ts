import { extractText, getDocumentProxy } from 'unpdf'
import { getStore } from '../data/store'
import type { Store } from '../data/store/types'
import type { JdSource, JdSourceKind, Job } from '../data/types'

export const JD_MAX_BYTES = 10 * 1024 * 1024
export const JD_MAX_PAGES = 20
/** Pasted/imported postings are plain text; refuse the whole page chrome. */
export const JD_MAX_TEXT_CHARS = 100_000

/** Blob keys are pdfRefIds (`<jobId>.pdf`). */
function isPdfKey(key: string): boolean {
	return key.endsWith('.pdf')
}

/** Extract readonly JD text from PDF bytes (local only). */
export async function extractJdText(pdf: ArrayBuffer): Promise<{ text: string; pageCount: number }> {
	// pdf.js detaches (transfers) the buffer it parses — hand it a copy so
	// the caller's bytes stay usable (e.g. saveJdPdf right after this).
	const proxy = await getDocumentProxy(new Uint8Array(pdf.slice(0)))
	const { totalPages, text } = await extractText(proxy, { mergePages: true })
	return { text: text.trim(), pageCount: totalPages }
}

/** Persist PDF bytes in the store. Returns the pdfRefId. */
export async function saveJdPdf(jobId: string, data: ArrayBuffer, store: Store = getStore()): Promise<string> {
	const pdfRefId = `${jobId}.pdf`
	await store.putBlob(pdfRefId, data)
	return pdfRefId
}

export async function loadJdPdf(pdfRefId: string, store: Store = getStore()): Promise<ArrayBuffer | null> {
	if (!isPdfKey(pdfRefId)) return null
	return store.getBlob(pdfRefId)
}

export async function deleteJdPdf(pdfRefId: string, store: Store = getStore()): Promise<void> {
	if (!isPdfKey(pdfRefId)) return
	await store.deleteBlob(pdfRefId)
}

export async function listJdPdfIds(store: Store = getStore()): Promise<string[]> {
	return (await store.listBlobs()).filter(isPdfKey)
}

/**
 * Give a duplicated job its own copy of the PDF bytes so the two jobs don't
 * share one blob. Returns the new pdfRefId, or null when the source is gone
 * (caller should then clear the dangling jdSource).
 */
export async function copyJdPdf(newJobId: string, pdfRefId: string, store: Store = getStore()): Promise<string | null> {
	const bytes = await loadJdPdf(pdfRefId, store)
	if (!bytes) return null
	return saveJdPdf(newJobId, bytes, store)
}

/** Delete every stored JD PDF that no live job references. */
export async function pruneJdPdfs(aliveRefIds: Set<string>, store: Store = getStore()): Promise<void> {
	const stored = await listJdPdfIds(store)
	await Promise.all(stored.filter((id) => !aliveRefIds.has(id)).map((id) => store.deleteBlob(id)))
}

/** All pdfRefIds referenced by a job list. */
export function referencedJdPdfs(jobs: Job[]): Set<string> {
	const refs = new Set<string>()
	for (const job of jobs) {
		if (job.jdSource?.pdfRefId) refs.add(job.jdSource.pdfRefId)
	}
	return refs
}

/** Object URL for the pdfium `<iframe>` viewer. Caller must revoke it. */
export function jdBlobUrl(data: ArrayBuffer, mime = 'application/pdf'): string {
	return URL.createObjectURL(new Blob([data], { type: mime }))
}

export interface AttachResult {
	error?: string
	warning?: string
	/** One-line follow-up worth showing (e.g. workflow declarations were reset). */
	notice?: string
}

/** Human label for the JD provenance, shared by the viewer, chat notice, and prompt. */
export function jdSourceLabel(job: Job): string | null {
	const src = job.jdSource
	if (!src) return job.jobDescription?.trim() ? 'attached' : null
	if (src.sourceKind === 'pdf')
		return `${src.filename || 'PDF'} (${src.pageCount} ${src.pageCount === 1 ? 'page' : 'pages'})`
	return sourceKindLabel(src.sourceKind)
}

/** Short noun phrase for a non-PDF source ("pasted text", "imported posting"). */
export function sourceKindLabel(kind: JdSourceKind): string {
	return kind === 'pasted' ? 'pasted text' : kind === 'import' ? 'imported posting' : 'PDF'
}

/**
 * Identity of the attached JD: changing the source (ref id or extraction
 * stamp) or the text length catches attaches, replaces, and removals without
 * diffing the (possibly long) extracted text. Pasted postings have no ref id,
 * so `extractedAt` carries the identity.
 */
export function jdFingerprint(job: Job): string {
	return `${job.jdSource?.pdfRefId ?? ''}|${job.jdSource?.extractedAt ?? ''}|${(job.jobDescription ?? '').length}`
}

/** Where new JD text comes from; `extractedAt` defaults to now. */
export interface JdContentSource {
	kind: JdSourceKind
	filename?: string
	pageCount?: number
	pdfRefId?: string
	extractedAt?: string
}

export interface JdContent {
	text: string
	source: JdContentSource
	/** Optional posting URL to record alongside the text (ignored when blank). */
	url?: string
}

/**
 * Single ingest path for job-description text: PDF extraction, pasted text,
 * and (later) bookmarklet imports all land here. It stamps provenance, keeps
 * `jobDescription` the only copy of the text, and drops the old PDF bytes when
 * the new source is not a PDF.
 */
export async function setJdContent(job: Job, content: JdContent, store: Store = getStore()): Promise<AttachResult> {
	if (job.kind === 'master') return { error: 'Master holds the shared content — attach the JD to a job instead.' }
	const text = (content.text ?? '').trim()
	// A scanned PDF can legitimately yield no text; inherited from the PDF path,
	// where the caller warns. Pasted/imported text must actually contain text.
	if (!text && content.source.kind !== 'pdf') return { error: 'Paste the posting text first.' }
	if (text.length > JD_MAX_TEXT_CHARS)
		return {
			error: `That posting is too long — paste the posting body only (max ${JD_MAX_TEXT_CHARS.toLocaleString()} characters).`,
		}

	// A different posting invalidates the explicit workflow declarations below.
	const beforePrint = jdFingerprint(job)
	const hadDeclarations = job.workflow?.analyzed === true || job.workflow?.ready === true
	const previousPdfRef = job.jdSource?.pdfRefId || ''
	const { source } = content
	job.jobDescription = text
	job.jdSource = {
		sourceKind: source.kind,
		filename: source.filename?.trim() || (source.kind === 'pdf' ? '' : `(${sourceKindLabel(source.kind)})`),
		pageCount: source.pageCount ?? 0,
		extractedAt: source.extractedAt ?? new Date().toISOString(),
		pdfRefId: source.pdfRefId ?? '',
	}
	const url = content.url?.trim()
	if (url) job.jobUrl = url

	let notice: string | undefined
	if (jdFingerprint(job) !== beforePrint) {
		// Declarations reset; the user's overrides and letter body are kept.
		job.workflow = { analyzed: false, analyzedBy: null, ready: false }
		if (hadDeclarations) notice = 'Posting changed — re-check before exporting.'
	}

	// A pasted/imported posting replaces the PDF: its bytes are orphaned now.
	// Best effort — `pruneJdPdfs` remains the backstop on the next restore.
	if (previousPdfRef && source.kind !== 'pdf' && previousPdfRef !== job.jdSource.pdfRefId) {
		try {
			await deleteJdPdf(previousPdfRef, store)
		} catch (error) {
			console.warn('[jd] dropping the replaced PDF failed:', error)
		}
	}
	return notice ? { notice } : {}
}

/** Replace a job's JD from a picked PDF file. Updates jobDescription (readonly) + jdSource. */
export async function attachJdPdf(
	job: Job,
	file: { name: string; size: number; arrayBuffer: () => Promise<ArrayBuffer> },
	store: Store = getStore(),
): Promise<AttachResult> {
	if (job.kind === 'master') return { error: 'Master holds the shared content — attach the JD to a job instead.' }
	if (file.size > JD_MAX_BYTES) return { error: 'That PDF is larger than 10MB.' }
	let buf: ArrayBuffer
	try {
		buf = await file.arrayBuffer()
	} catch (error) {
		console.error('[jd] reading the upload failed:', error)
		return { error: 'Could not read that PDF.' }
	}
	let text: string
	let pageCount: number
	try {
		;({ text, pageCount } = await extractJdText(buf))
	} catch (error) {
		console.error('[jd] text extraction failed:', error)
		return { error: 'Could not read that PDF.' }
	}
	try {
		const pdfRefId = await saveJdPdf(job.id, buf, store)
		const res = await setJdContent(
			job,
			{ text, source: { kind: 'pdf', filename: file.name, pageCount, pdfRefId } },
			store,
		)
		if (res.error) return res
		if (!text.trim())
			return { ...res, warning: 'No selectable text in this PDF — the agent will work from the filename only.' }
		return res
	} catch (error) {
		console.error('[jd] storing the PDF failed:', error)
		return { error: 'Could not store that PDF.' }
	}
}

/** Type re-export so callers can address provenance without importing types.ts. */
export type { JdSource }
