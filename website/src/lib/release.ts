import fs from 'node:fs';
import path from 'node:path';

function resolveCargoTomlPath(): string {
	const candidates = [
		path.resolve(process.cwd(), '../crates/zmark_app/Cargo.toml'),
		path.resolve(process.cwd(), 'crates/zmark_app/Cargo.toml'),
	];
	for (const candidate of candidates) {
		if (fs.existsSync(candidate)) {
			return candidate;
		}
	}
	throw new Error(`Unable to locate crates/zmark_app/Cargo.toml from ${process.cwd()}`);
}

const cargoTomlPath = resolveCargoTomlPath();
const cargoToml = fs.readFileSync(cargoTomlPath, 'utf8');
const versionMatch = cargoToml.match(/^version\s*=\s*"([^"]+)"/m);

if (!versionMatch) {
	throw new Error(`Unable to parse version from ${cargoTomlPath}`);
}

export const APP_VERSION = versionMatch[1];
export const RELEASE_TAG = `v${APP_VERSION}`;
export const REPO_URL = 'https://github.com/2716190547/zmark';
export const RELEASES_URL = `${REPO_URL}/releases`;
export const RELEASE_TAG_URL = `${RELEASES_URL}/tag/${RELEASE_TAG}`;
export const GITEE_RELEASES_URL = 'https://gitee.com/zeng_sc/zmark-releases/releases';
export const GITEE_TAG_URL = `${GITEE_RELEASES_URL}/tag/${RELEASE_TAG}`;

export const RELEASE_ASSETS = {
	'macos-dmg': `${RELEASES_URL}/download/${RELEASE_TAG}/ZMark-${APP_VERSION}.dmg`,
	'macos-zip': `${RELEASES_URL}/download/${RELEASE_TAG}/ZMark-${APP_VERSION}.zip`,
	'win-exe': `${RELEASES_URL}/download/${RELEASE_TAG}/ZMark-${APP_VERSION}-setup.exe`,
	'linux-deb': `${RELEASES_URL}/download/${RELEASE_TAG}/ZMark-${APP_VERSION}-linux-x86_64.deb`,
	'linux-tar': `${RELEASES_URL}/download/${RELEASE_TAG}/ZMark-${APP_VERSION}-linux-x86_64.tar.gz`,
} as const;
