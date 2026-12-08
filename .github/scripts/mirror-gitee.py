from concurrent.futures import ThreadPoolExecutor
import json
import os
import pathlib
import re
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

SOURCE = '2716190547/zmark'
TARGET = 'https://gitee.com/api/v5/repos/zeng_sc/zmark-releases'
TOKEN = os.environ['GITEE_TOKEN']
HEADERS = {'Authorization': f'Bearer {TOKEN}', 'User-Agent': 'zmark-release-mirror'}


def api(path, data=None, method=None, content_type=None):
    headers = dict(HEADERS)
    if content_type:
        headers['Content-Type'] = content_type
    request = urllib.request.Request(TARGET + path, data=data, headers=headers, method=method)
    with urllib.request.urlopen(request, timeout=120) as response:
        return json.load(response)


def upload_asset(release_id, path):
    config = ''.join(f'header = {json.dumps(f"{name}: {value}")}\n' for name, value in HEADERS.items())
    result = subprocess.run([
        'curl', '--silent', '--show-error', '--fail-with-body',
        '--connect-timeout', '20', '--max-time', '900',
        '--speed-limit', '1024', '--speed-time', '90', '--config', '-',
        '--form', f'file=@{path};type=application/octet-stream',
        f'{TARGET}/releases/{release_id}/attach_files',
    ], input=config, text=True, capture_output=True, check=True)
    return json.loads(result.stdout)


def asset_url(tag, name):
    return f'https://gitee.com/zeng_sc/zmark-releases/releases/download/{tag}/{name}'


def verified_asset(release, tag, name):
    existing = next((asset for asset in (release.get('assets') or []) if asset.get('name') == name), None)
    if not existing:
        return False
    if existing.get('browser_download_url') != asset_url(tag, name):
        raise SystemExit(f'Unexpected mirror URL for {name}')
    return True


def mirror_asset(release_id, tag, path, attempts=range(1, 4)):
    name = path.name
    for attempt in attempts:
        started = time.monotonic()
        print(f'Uploading {name} (attempt {attempt}/3)')
        try:
            asset = upload_asset(release_id, path)
        except subprocess.CalledProcessError as error:
            elapsed = time.monotonic() - started
            print(f'Upload of {name} failed after {elapsed:.1f}s (curl {error.returncode}): {error.stderr.strip()}')
            # The server might have saved the file before the response timed out.
            if verified_asset(api('/releases/tags/' + tag), tag, name):
                print(f'{name} is already present')
                return True
            if attempt != attempts[-1]:
                time.sleep(5 * attempt)
        else:
            if asset.get('browser_download_url') != asset_url(tag, name):
                raise SystemExit(f'Unexpected uploaded URL for {name}')
            print(f'Uploaded {name} in {time.monotonic() - started:.1f}s')
            return True
    return False


def mirror_latest_release():
    source_release = json.loads(subprocess.check_output([
        'gh', 'release', 'view', '--repo', SOURCE, '--json', 'tagName,body',
    ]))
    tag = source_release['tagName']
    if not re.fullmatch(r'v[0-9]+\.[0-9]+\.[0-9]+', tag):
        raise SystemExit(f'Unsupported release tag: {tag}')
    version = tag[1:]
    installers = [f'ZMark-{version}.zip', f'ZMark-{version}-setup.exe']
    manifests = ['latest.json', 'latest-windows.json']
    release_path = '/releases/tags/' + tag
    try:
        release = api(release_path)
    except urllib.error.HTTPError as error:
        if error.code != 404:
            raise
        release = None

    names = installers + manifests
    missing = [name for name in names if release is None or not verified_asset(release, tag, name)]
    if not missing:
        print(f'All four assets for {tag} are already present')
        return

    with tempfile.TemporaryDirectory() as directory:
        args = ['gh', 'release', 'download', tag, '--repo', SOURCE, '--dir', directory]
        for name in missing:
            args.extend(['--pattern', name])
        print(f'Downloading {len(missing)} missing assets for {tag} from GitHub')
        subprocess.run(args, check=True)

        if release is None:
            payload = json.dumps({
                'tag_name': tag,
                'name': 'ZMark ' + tag,
                'body': source_release.get('body') or 'ZMark release downloads mirrored from GitHub.',
                'target_commitish': 'master',
            }).encode()
            release = api('/releases', payload, 'POST', 'application/json')
        release_id = release['id']

        installer_paths = [pathlib.Path(directory) / name for name in installers if name in missing]
        # Retry serially if Gitee rejects simultaneous uploads to this release.
        with ThreadPoolExecutor(max_workers=2) as pool:
            uploads = [pool.submit(mirror_asset, release_id, tag, path, range(1, 2)) for path in installer_paths]
        if installer_paths:
            release = api(release_path)
        for path, upload in zip(installer_paths, uploads):
            if not upload.result() and not verified_asset(release, tag, path.name):
                print(f'Retrying {path.name} serially')
                if not mirror_asset(release_id, tag, path, range(2, 4)):
                    raise SystemExit(f'Could not upload {path.name} after 3 attempts')
                release = api(release_path)
        for name in installers:
            if not verified_asset(release, tag, name):
                raise SystemExit(f'Uploaded installer not found: {name}')
        for name in manifests:
            if name in missing and not mirror_asset(release_id, tag, pathlib.Path(directory) / name):
                raise SystemExit(f'Could not upload {name} after 3 attempts')

        release = api(release_path)
        for name in names:
            if not verified_asset(release, tag, name):
                raise SystemExit(f'Uploaded asset not found: {name}')
        print(f'All four assets for {tag} verified')


if __name__ == '__main__':
    mirror_latest_release()
