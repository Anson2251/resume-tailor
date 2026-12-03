import { app, BrowserWindow, dialog, ipcMain, safeStorage, shell } from 'electron'
import type { IpcMainInvokeEvent } from 'electron'
import * as path from 'node:path'
import * as fs from 'node:fs/promises'
import { PDFDocument } from 'pdf-lib'
import { getBackend, peekStoredTheme, registerDbIpc } from './db'

const DEV_URL = process.env.ELECTRON_DEV_URL || 'http://localhost:5173'

// Runtime window icon (Linux window decorations; macOS uses the bundle .icns,
// Windows the exe .ico — both set via electron-builder, this is a no-op there).
// The file ships in dist/ (Vite copies public/ there) when packaged.
function runtimeIconPath(): string {
	return app.isPackaged
		? path.join(__dirname, '../../dist/icons/icon-512.png')
		: path.join(__dirname, '../../public/icons/icon-512.png')
}

interface PdfExportResult {
	ok: boolean
	canceled?: boolean
	path?: string
	error?: string
}

// ---------------------------------------------------------------------------
// PDF export via webContents.printToPDF (no print dialog).
// The renderer's print CSS (@page A4, zero margins, .no-print hidden) already
// describes the exact output, so the options below just mirror it.
// ---------------------------------------------------------------------------
let lastPdfDir: string | null = null

async function exportPdf(
	event: IpcMainInvokeEvent,
	filename: unknown,
	pageSize: unknown,
	title: unknown,
	author: unknown,
	subject: unknown,
): Promise<PdfExportResult> {
	const win = BrowserWindow.fromWebContents(event.sender) || mainWindow
	if (!win || win.isDestroyed()) return { ok: false, error: 'no-window' }
	// Never trust the renderer with a path: keep only a file name.
	const safeName =
		typeof filename === 'string' && filename.trim()
			? path
					.basename(filename.trim())
					.replace(/[^\w\-. ]+/g, '')
					.slice(0, 120) || 'resume.pdf'
			: 'resume.pdf'
	const withExt = safeName.toLowerCase().endsWith('.pdf') ? safeName : `${safeName}.pdf`
	const isCoverLetter = withExt.toLowerCase().includes('cover') || withExt.toLowerCase().includes('letter')
	try {
		const { canceled, filePath } = await dialog.showSaveDialog(win, {
			title: isCoverLetter ? 'Export cover letter as PDF' : 'Export resume as PDF',
			defaultPath: path.join(lastPdfDir || app.getPath('documents'), withExt),
			filters: [{ name: 'PDF documents', extensions: ['pdf'] }],
		})
		if (canceled || !filePath) return { ok: true, canceled: true }
		lastPdfDir = path.dirname(filePath)
		// Matches the "Save as PDF, margins None" flow of the web app:
		// CSS @page (margin 0) wins, backgrounds (accent colors) kept.
		const data = await win.webContents.printToPDF({
			preferCSSPageSize: true,
			pageSize: pageSize === 'Letter' ? 'Letter' : 'A4',
			margins: { top: 0, bottom: 0, left: 0, right: 0 },
			printBackground: true,
		})
		// printToPDF leaves the document metadata blank, so after the user
		// picks a path we stamp title/author/subject via pdf-lib before
		// writing the file — readers and ATS parsers pick these up.
		const clean = (v: unknown): string =>
			typeof v === 'string'
				? v
						.replace(/\.pdf$/i, '')
						.trim()
						.slice(0, 200)
				: ''
		const docTitle = clean(title) || withExt.replace(/\.pdf$/i, '')
		const docAuthor = clean(author)
		const docSubject = clean(subject)
		let bytes: Uint8Array = data
		try {
			const pdf = await PDFDocument.load(data)
			pdf.setTitle(docTitle)
			if (docAuthor) pdf.setAuthor(docAuthor)
			if (docSubject) pdf.setSubject(docSubject)
			// Generic, unbranded, and accurate: Chromium rendered the HTML and Skia
			// wrote the bytes, so this matches any Chrome "Save as PDF" and carries
			// no "Resume Tailor" trace for a recruiter to see in document info.
			pdf.setCreator('Chromium')
			pdf.setProducer('Skia/PDF')
			pdf.setCreationDate(new Date())
			pdf.setModificationDate(new Date())
			bytes = await pdf.save()
		} catch (err) {
			console.error('[pdf] metadata stamp failed, exporting as-is:', err)
		}
		await fs.writeFile(filePath, bytes)
		return { ok: true, path: filePath }
	} catch (err) {
		console.error('[pdf] export failed:', err)
		return { ok: false, error: err instanceof Error ? err.message : String(err) }
	}
}

function registerPdfIpc(): void {
	ipcMain.handle(
		'resume-tailor:export-pdf',
		(event, filename: unknown, pageSize: unknown, title: unknown, author: unknown, subject: unknown) =>
			exportPdf(event, filename, pageSize, title, author, subject),
	)
	ipcMain.on('resume-tailor:reveal-in-folder', (_event, filePath: unknown) => {
		if (typeof filePath === 'string' && filePath) shell.showItemInFolder(filePath)
	})
}

// ---------------------------------------------------------------------------
// External links: always open in the system browser, never inside the app.
// Anchor tags with target="_blank" (GitHub button, markdown links in the
// resume preview, agent chat content) would otherwise navigate the app window
// away from the workspace or open a second Electron window.
// ---------------------------------------------------------------------------
function isSafeExternalUrl(value: unknown): value is string {
	if (typeof value !== 'string') return false
	try {
		const parsed = new URL(value)
		return parsed.protocol === 'https:' || parsed.protocol === 'http:'
	} catch {
		return false
	}
}

function isSameOrigin(a: string, b: string): boolean {
	try {
		return new URL(a).origin === new URL(b).origin
	} catch {
		return false
	}
}

function registerExternalLinks(): void {
	ipcMain.handle('resume-tailor:open-external', (_event, url: unknown) => {
		if (!isSafeExternalUrl(url)) return false
		void shell.openExternal(url)
		return true
	})
}

// ---------------------------------------------------------------------------
// Agent keys (OS keychain via safeStorage) + JD PDFs (app-data files).
// ---------------------------------------------------------------------------
// Agent keys (OS keychain via safeStorage, encrypted in agent-keys.json).
// Workspace/settings docs and JD PDF blobs live in the unified SQLite store
// instead (see db.ts) and never enter the workspace JSON as bytes.
// ---------------------------------------------------------------------------
const KEYS_FILENAME = 'agent-keys.json'

function keysFilePath(): string {
	return path.join(app.getPath('userData'), KEYS_FILENAME)
}

async function readKeyFile(): Promise<Record<string, string>> {
	try {
		const raw = await fs.readFile(keysFilePath(), 'utf-8')
		const parsed: unknown = JSON.parse(raw)
		return parsed && typeof parsed === 'object' ? (parsed as Record<string, string>) : {}
	} catch {
		return {}
	}
}

function registerAgentIpc(): void {
	ipcMain.handle('agent-key:set', async (_event, provider: unknown, key: unknown) => {
		if (typeof provider !== 'string' || typeof key !== 'string' || !provider || !key) return false
		if (!safeStorage.isEncryptionAvailable()) return false
		const store = await readKeyFile()
		store[provider] = safeStorage.encryptString(key).toString('base64')
		await fs.mkdir(path.dirname(keysFilePath()), { recursive: true })
		await fs.writeFile(keysFilePath(), JSON.stringify(store), 'utf-8')
		return true
	})
	ipcMain.handle('agent-key:get', async (_event, provider: unknown) => {
		if (typeof provider !== 'string' || !provider) return null
		const store = await readKeyFile()
		const cipher = store[provider]
		if (!cipher) return null
		try {
			return safeStorage.decryptString(Buffer.from(cipher, 'base64'))
		} catch (err) {
			console.error('[agent-key] decrypt failed:', err)
			return null
		}
	})
	ipcMain.handle('agent-key:delete', async (_event, provider: unknown) => {
		if (typeof provider !== 'string' || !provider) return false
		const store = await readKeyFile()
		delete store[provider]
		await fs.writeFile(keysFilePath(), JSON.stringify(store), 'utf-8')
		return true
	})
}

// ---------------------------------------------------------------------------
// Windows: splash first (avoids a blank screen while the renderer boots),
// main window shown only once content is ready.
// ---------------------------------------------------------------------------
let splashWindow: BrowserWindow | null = null
let mainWindow: BrowserWindow | null = null
let mainReadyToShow = false
let rendererReady = false
let splashClosed = false

function createSplashWindow(): Promise<void> {
	splashWindow = new BrowserWindow({
		width: 400,
		height: 300,
		frame: false,
		resizable: false,
		alwaysOnTop: true,
		center: true,
		show: true,
		backgroundColor: '#0f172a',
		webPreferences: {
			contextIsolation: true,
			nodeIntegration: false,
		},
	})
	splashWindow.on('closed', () => {
		splashWindow = null
	})
	// NB: splash.html lives next to the sources, not in dist/.
	return splashWindow.loadFile(path.join(__dirname, '../splash.html')).then(() => undefined)
}

function createMainWindow(): void {
	const isMac = process.platform === 'darwin'
	mainWindow = new BrowserWindow({
		width: 1280,
		height: 860,
		minWidth: 960,
		minHeight: 640,
		show: false, // revealed via maybeRevealMain() once content is ready
		backgroundColor: '#f1f5f9',
		autoHideMenuBar: true,
		// Single title bar: the native title text is hidden so it doesn't
		// duplicate the app's own header. Native window controls stay —
		// traffic lights on macOS, caption buttons via overlay on Windows/Linux —
		// and the header's top strip acts as the drag handle (see #topbar CSS).
		title: 'Resume Tailor',
		icon: runtimeIconPath(),
		titleBarStyle: isMac ? 'hiddenInset' : 'hidden',
		titleBarOverlay: isMac ? undefined : { color: '#ffffff', symbolColor: '#0f172a', height: 36 },
		webPreferences: {
			preload: path.join(__dirname, 'preload.js'),
			contextIsolation: true,
			nodeIntegration: false,
			sandbox: true,
		},
		trafficLightPosition: { x: 16, y: 16 },
	})
	mainWindow.on('ready-to-show', () => {
		mainReadyToShow = true
		maybeRevealMain()
	})
	mainWindow.on('closed', () => {
		mainWindow = null
	})
	// External links (target="_blank" anchors, window.open) open in the
	// system browser instead of navigating the app or spawning a new window.
	mainWindow.webContents.setWindowOpenHandler(({ url }) => {
		if (isSafeExternalUrl(url)) void shell.openExternal(url)
		return { action: 'deny' }
	})
	// Plain anchors without target="_blank" (markdown in the resume/letter
	// preview) trigger a same-window navigation instead of window.open, so
	// they bypass the handler above. Keep the app on its own origin and send
	// everything else to the system browser.
	mainWindow.webContents.on('will-navigate', (event, url) => {
		if (isSameOrigin(url, mainWindow?.webContents.getURL() ?? '')) return
		event.preventDefault()
		if (isSafeExternalUrl(url)) void shell.openExternal(url)
	})
	// Fullscreen hides the OS controls, so tell the renderer to collapse the
	// header's top strip (it would otherwise sit there as dead space).
	mainWindow.on('enter-full-screen', () => sendFullscreenChanged(true))
	mainWindow.on('leave-full-screen', () => sendFullscreenChanged(false))
	configureDevCorsBypass(mainWindow)
}

// ---------------------------------------------------------------------------
// Dev-only CORS bypass for LLM provider APIs.
// The dev renderer loads from the Vite server (origin http://localhost:5173)
// and calls providers directly via fetch(), so providers that don't return
// CORS headers (e.g. opencode.ai zen) fail preflight in dev. Packaged builds
// load from file:// and are unaffected, so this is a no-op there — webSecurity
// stays enabled and packaged behavior is untouched.
// ---------------------------------------------------------------------------
function configureDevCorsBypass(win: BrowserWindow): void {
	if (app.isPackaged) return
	win.webContents.session.webRequest.onHeadersReceived({ urls: ['https://*/*'] }, (details, callback) => {
		const headers: Record<string, string[]> = { ...(details.responseHeaders ?? {}) }
		const has = (name: string): boolean => Object.keys(headers).some((k) => k.toLowerCase() === name)
		if (!has('access-control-allow-origin')) headers['Access-Control-Allow-Origin'] = ['*']
		if (details.method === 'OPTIONS') {
			if (!has('access-control-allow-methods'))
				headers['Access-Control-Allow-Methods'] = ['GET, POST, PUT, PATCH, DELETE, OPTIONS']
			if (!has('access-control-allow-headers')) headers['Access-Control-Allow-Headers'] = ['*']
			if (!has('access-control-max-age')) headers['Access-Control-Max-Age'] = ['86400']
			// Some providers (e.g. opencode.ai) answer the CORS preflight with a
			// non-2xx status, which fails the check even with the headers above.
			// The preflight body is ignored by Chromium, so report it as 200;
			// the real POST that follows still carries the server's own status.
			if (details.statusCode < 200 || details.statusCode >= 300) {
				callback({ responseHeaders: headers, statusLine: 'HTTP/1.1 200 OK' })
				return
			}
		}
		callback({ responseHeaders: headers })
	})
}

function sendFullscreenChanged(fullscreen: boolean): void {
	try {
		if (mainWindow && !mainWindow.isDestroyed()) {
			mainWindow.webContents.send('resume-tailor:fullscreen-changed', fullscreen)
		}
	} catch (err) {
		console.error('[titlebar] fullscreen notify failed:', err)
	}
}

// Keep the Windows/Linux caption-button overlay readable in both themes.
// macOS traffic lights need no theming, so this is a no-op there.
let lastOverlayDark: boolean | null = null
function syncTitleBarOverlay(theme: string): void {
	if (process.platform === 'darwin') return
	const dark = theme === 'dark'
	if (dark === lastOverlayDark || !mainWindow || mainWindow.isDestroyed()) return
	lastOverlayDark = dark
	try {
		mainWindow.setTitleBarOverlay({
			color: dark ? '#0f172a' : '#ffffff',
			symbolColor: dark ? '#e2e8f0' : '#0f172a',
			height: 36,
		})
	} catch (err) {
		console.error('[titlebar] overlay sync failed:', err)
	}
}

function maybeRevealMain(): void {
	// Show as soon as the renderer has painted real content; if the renderer
	// never signals (e.g. load failure), fall back to ready-to-show so we
	// never trap the user on the splash.
	if (splashClosed || !mainWindow || !mainReadyToShow) return
	if (!rendererReady) return
	revealMain()
}

function revealMain(): void {
	if (splashClosed) return
	splashClosed = true
	if (splashWindow && !splashWindow.isDestroyed()) splashWindow.close()
	if (mainWindow && !mainWindow.isDestroyed() && !mainWindow.isVisible()) mainWindow.show()
}

async function loadRenderer(): Promise<void> {
	const win = mainWindow
	if (!win) return
	if (!app.isPackaged) {
		// Dev: prefer the Vite server so HMR works; fall back to a local
		// build if the dev server isn't running.
		try {
			await win.loadURL(DEV_URL)
			return
		} catch {
			console.warn(`[electron] dev server not reachable at ${DEV_URL}, falling back to dist/`)
		}
	}
	await win.loadFile(path.join(__dirname, '../../dist/index.html'))
}

let ipcRegistered = false

/** One-time IPC wiring: ipcMain.handle throws on a second registration. */
function registerAllIpc(): void {
	if (ipcRegistered) return
	ipcRegistered = true
	registerDbIpc()
	registerPdfIpc()
	registerAgentIpc()
	registerExternalLinks()

	ipcMain.on('resume-tailor:renderer-ready', () => {
		rendererReady = true
		maybeRevealMain()
	})
}

let openingWindows = false
let fallbackTimer: ReturnType<typeof setTimeout> | null = null

/** Repeatable window open: first launch and macOS dock-icon re-open. */
async function openWindows(): Promise<void> {
	if (openingWindows) return
	openingWindows = true
	try {
		// Fresh open state — stale flags from a previous close would otherwise
		// leave the new windows stuck on (or skipping) the splash.
		splashClosed = false
		rendererReady = false
		mainReadyToShow = false
		if (fallbackTimer !== null) {
			clearTimeout(fallbackTimer)
			fallbackTimer = null
		}

		await createSplashWindow()
		createMainWindow()
		// Theme the caption buttons before first paint from the stored theme.
		// Touch the backend early so the SQLite/file store is ready for the renderer.
		void getBackend()
		peekStoredTheme().then((theme) => {
			if (theme === 'light' || theme === 'dark') syncTitleBarOverlay(theme)
		})

		// Safety net: never leave the user staring at the splash forever.
		fallbackTimer = setTimeout(revealMain, 8000)

		await loadRenderer()
	} finally {
		openingWindows = false
	}
}

async function boot(): Promise<void> {
	registerAllIpc()
	await openWindows()
}

// Single instance: focus the existing window instead of opening a second copy.
if (!app.requestSingleInstanceLock()) {
	app.quit()
} else {
	app.on('second-instance', () => {
		if (mainWindow) {
			if (mainWindow.isMinimized()) mainWindow.restore()
			if (!mainWindow.isVisible()) mainWindow.show()
			mainWindow.focus()
		}
	})

	app
		.whenReady()
		.then(boot)
		.catch((err) => {
			console.error('[electron] boot failed:', err)
			app.quit()
		})

	app.on('window-all-closed', () => {
		if (process.platform !== 'darwin') app.quit()
	})

	app.on('activate', () => {
		if (BrowserWindow.getAllWindows().length === 0) {
			// macOS: closing the window doesn't quit the app, so a dock click
			// re-opens windows without re-registering IPC (which would throw).
			openWindows().catch((err) => {
				console.error('[electron] re-open failed:', err)
			})
		} else if (mainWindow && !mainWindow.isVisible()) mainWindow.show()
	})
}
