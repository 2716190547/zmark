// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
	site: 'https://2716190547.github.io',
	base: '/zmark',
	integrations: [
		starlight({
			title: 'ZMark',
			logo: { src: './src/assets/logo.png' },
			favicon: '/favicon.png',
			social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/2716190547/zmark' }],
			defaultLocale: 'root',
			locales: {
				root: { label: 'English', lang: 'en' },
				'zh-cn': { label: '简体中文', lang: 'zh-CN' },
			},
			customCss: ['./src/styles/custom.css'],
			components: {
				Head: './src/components/DocsHead.astro',
			},
			expressiveCode: {
				themes: ['vitesse-dark', 'vitesse-light'],
				defaultProps: {
					frame: 'code',
				},
				styleOverrides: {
					borderRadius: '0.5rem',
					borderWidth: '1px',
					borderColor: 'var(--sl-color-hairline-light)',
					codeFontFamily: 'var(--__sl-font-mono)',
					codeFontSize: '0.875rem',
					codeLineHeight: '1.65',
					codeBackground: 'var(--zm-code-bg)',
					frames: {
						frameBoxShadowCssValue: 'none',
						editorBackground: 'var(--zm-code-bg)',
						terminalBackground: 'var(--zm-code-bg)',
						editorTabBarBackground: 'var(--zm-chrome)',
						editorTabBarBorderBottomColor: 'var(--sl-color-hairline-light)',
						editorActiveTabBackground: 'var(--zm-code-bg)',
						editorActiveTabIndicatorTopColor: 'var(--sl-color-accent)',
						terminalTitlebarBackground: 'var(--zm-chrome)',
						terminalTitlebarBorderBottomColor: 'var(--sl-color-hairline-light)',
						inlineButtonForeground: 'var(--sl-color-gray-3)',
						inlineButtonBorder: 'var(--sl-color-hairline-light)',
					},
				},
			},
			sidebar: [
				{ label: 'Download', translations: { 'zh-CN': '下载' }, slug: 'download' },
				{
					label: 'Guides',
					translations: { 'zh-CN': '使用指南' },
					items: [
						{ slug: 'guides/getting-started' },
						{ slug: 'guides/shortcuts' },
						{ slug: 'guides/build' },
					],
				},
			],
		}),
	],
});
