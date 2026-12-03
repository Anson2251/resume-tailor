<script setup lang="ts">
import { computed } from 'vue'
import { NConfigProvider, NDialogProvider, NGlobalStyle, NMessageProvider, darkTheme } from 'naive-ui'
import App from '../App.vue'
import { darkThemeOverrides, lightThemeOverrides } from '../theme/tokens'
import { useTheme } from '../theme/useTheme'

const { isDark } = useTheme()
const theme = computed(() => (isDark.value ? darkTheme : null))
const themeOverrides = computed(() => (isDark.value ? darkThemeOverrides : lightThemeOverrides))
</script>

<template>
	<NConfigProvider :theme="theme" :theme-overrides="themeOverrides">
		<NGlobalStyle />
		<NDialogProvider>
			<NMessageProvider>
				<App />
			</NMessageProvider>
		</NDialogProvider>
	</NConfigProvider>
</template>
