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
