import { createApp } from 'vue'
import AppThemeProvider from './components/AppThemeProvider.vue'
import './style.css'
import { openExternalUrl } from './data/persistence'

// Tag the OS for Electron title-bar CSS (top strip for the OS controls).
if (window.electronAPI?.platform) {
	document.body.dataset.electronPlatform = window.electronAPI.platform
}

// Fullscreen hides the OS controls — collapse the header's top strip.
window.electronAPI?.onFullscreenChanged?.((fullscreen) => {
	document.body.dataset.electronFullscreen = fullscreen ? 'true' : 'false'
})

// External links rendered as plain anchors (markdown in the resume/letter
// preview, agent chat) would navigate the Electron window away from the app.
// Catch them here and hand the URL to the system browser instead.
if (window.electronAPI?.isElectron) {
	document.addEventListener('click', (event) => {
		if (event.defaultPrevented || event.button !== 0) return
		const anchor = (event.target as Element | null)?.closest?.('a[href]')
		if (!(anchor instanceof HTMLAnchorElement)) return
		const href = anchor.href
		if (!/^https?:\/\//i.test(href)) return
		event.preventDefault()
		openExternalUrl(href)
	})
}

const app = createApp(AppThemeProvider)
app.mount('#app')

// Remove the static boot splash once Vue has mounted; AppSplash takes over
// until the workspace file has loaded.
requestAnimationFrame(() => {
	document.getElementById('boot-splash')?.remove()
})
