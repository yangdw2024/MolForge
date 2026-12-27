import { spawn, spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

export const VERSION = '0.14.0';
export const GITHUB_REPO = 'yangdw2024/MolForge';
export const RELEASE_URL = `https://github.com/${GITHUB_REPO}/releases/tag/v${VERSION}`;

function isRunnable(filePath) {
  try {
    if (!filePath) return false;
    const st = fs.statSync(filePath);
    if (!st.isFile()) return false;
    if (process.platform !== 'win32') {
      fs.accessSync(filePath, fs.constants.X_OK);
    }
    return true;
  } catch {
    return false;
  }
}

function searchPath(exeName) {
  const envPath = process.env.PATH || '';
  for (const dir of envPath.split(path.delimiter)) {
    if (!dir) continue;
    const cand = path.join(dir, exeName);
    if (isRunnable(cand)) return cand;
  }
  return null;
}

export function getCacheDir() {
  if (process.platform === 'win32') {
    const base = process.env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local');
    return path.join(base, 'MolForge', 'cache', `v${VERSION}`);
  }
  const base = process.env.XDG_CACHE_HOME || path.join(os.homedir(), '.cache');
  return path.join(base, 'molforge', `v${VERSION}`);
}

export function getPlatformAssetSpec() {
  const plat = process.platform;
  const arch = process.arch;
  if (plat === 'win32' && arch === 'x64') {
    return { target: 'windows-x64', ext: 'zip', binName: 'molforge-server.exe' };
  }
  if (plat === 'linux' && arch === 'x64') {
    return { target: 'linux-x64', ext: 'tar.gz', binName: 'molforge-server' };
  }
  if (plat === 'darwin' && (arch === 'arm64' || arch === 'x64')) {
    return { target: 'macos-arm64', ext: 'tar.gz', binName: 'molforge-server' };
  }
  throw new Error(
    `Unsupported platform/arch (${plat}/${arch}) for prebuilt molforge-server. Build from source or check ${RELEASE_URL}`
  );
}

export function findStudioBinary() {
  const explicit = process.env.MOLFORGE_STUDIO_BIN?.trim();
  if (explicit) return isRunnable(explicit) ? path.resolve(explicit) : null;

  const exe = process.platform === 'win32' ? 'MolForge Studio.exe' : 'molforge-studio';
  const cwd = process.cwd();
  const candidates = [
    path.resolve(cwd, 'desktop', 'release', 'win-unpacked', exe),
    path.resolve(cwd, 'release', 'win-unpacked', exe),
  ];
  if (process.platform === 'win32') {
    const localApp = process.env.LOCALAPPDATA || '';
    if (localApp) {
      candidates.push(path.join(localApp, 'Programs', 'MolForge Studio', exe));
    }
  }
  for (const cand of candidates) {
    if (isRunnable(cand)) return cand;
  }
  return searchPath(exe);
}

export function findServerBinary() {
  const explicit = process.env.MOLFORGE_SERVER_BIN?.trim();
  if (explicit) return isRunnable(explicit) ? path.resolve(explicit) : null;

  const exe = process.platform === 'win32' ? 'molforge-server.exe' : 'molforge-server';
  const cwd = process.cwd();
  const candidates = [
    path.resolve(cwd, 'desktop', 'resources', 'core', exe),
    path.resolve(cwd, 'molforge-core', 'target', 'release', exe),
    path.resolve(cwd, 'target', 'release', exe),
    path.join(getCacheDir(), exe),
  ];
  if (process.platform === 'win32') {
    const localApp = process.env.LOCALAPPDATA || '';
    if (localApp) {
      candidates.push(path.join(localApp, 'Programs', 'MolForge Studio', 'resources', 'core', exe));
    }
  }
  for (const cand of candidates) {
    if (isRunnable(cand)) return cand;
  }
  return searchPath(exe);
}

async function fetchBuffer(url) {
  const res = await fetch(url, {
    redirect: 'follow',
    headers: { 'User-Agent': `@yangdw2024/molforge/${VERSION}` },
  });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} downloading ${url}`);
  }
  return Buffer.from(await res.arrayBuffer());
}

function parseSha256Sums(text, assetName) {
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const match = line.match(/^([a-fA-F0-9]{64})\s+\*?(.+)$/);
    if (match && path.basename(match[2].trim()) === assetName) {
      return match[1].toLowerCase();
    }
  }
  return null;
}

export async function ensureServerBinary({ quiet = false } = {}) {
  const existing = findServerBinary();
  if (existing) return existing;

  const { target, ext, binName } = getPlatformAssetSpec();
  const assetName = `molforge-server-v${VERSION}-${target}.${ext}`;
  const baseUrl = `https://github.com/${GITHUB_REPO}/releases/download/v${VERSION}`;
  const cacheDir = getCacheDir();
  fs.mkdirSync(cacheDir, { recursive: true });

  const log = (msg) => {
    if (!quiet) console.error(`[molforge] ${msg}`);
  };

  log(`Downloading ${assetName} from GitHub Releases v${VERSION} ...`);
  const [archiveBuf, sumsBuf] = await Promise.all([
    fetchBuffer(`${baseUrl}/${assetName}`),
    fetchBuffer(`${baseUrl}/SHA256SUMS.txt`),
  ]);

  const expectedHash = parseSha256Sums(sumsBuf.toString('utf8'), assetName);
  const actualHash = crypto.createHash('sha256').update(archiveBuf).digest('hex').toLowerCase();
  if (!expectedHash) {
    throw new Error(`SHA256SUMS.txt missing entry for ${assetName}; refusing unverified binary.`);
  }
  if (actualHash !== expectedHash) {
    throw new Error(
      `SHA-256 mismatch for ${assetName}: expected ${expectedHash}, got ${actualHash}`
    );
  }
  log(`SHA-256 verified (${actualHash.slice(0, 12)}...). Extracting to ${cacheDir}`);

  const archivePath = path.join(cacheDir, assetName);
  fs.writeFileSync(archivePath, archiveBuf);

  if (ext === 'zip') {
    const ps = spawnSync(
      'powershell',
      [
        '-NoProfile',
        '-NonInteractive',
        '-Command',
        `Expand-Archive -LiteralPath '${archivePath.replace(/'/g, "''")}' -DestinationPath '${cacheDir.replace(/'/g, "''")}' -Force`,
      ],
      { stdio: 'pipe' }
    );
    if (ps.status !== 0) {
      throw new Error(`Failed to extract ${assetName}: ${ps.stderr?.toString('utf8') || ps.status}`);
    }
  } else {
    const tar = spawnSync('tar', ['-xzf', archivePath, '-C', cacheDir], { stdio: 'pipe' });
    if (tar.status !== 0) {
      throw new Error(`Failed to extract ${assetName}: ${tar.stderr?.toString('utf8') || tar.status}`);
    }
  }
  try {
    fs.unlinkSync(archivePath);
  } catch {
    // non-fatal cleanup
  }

  const binPath = path.join(cacheDir, binName);
  if (process.platform !== 'win32' && fs.existsSync(binPath)) {
    fs.chmodSync(binPath, 0o755);
  }
  if (!isRunnable(binPath)) {
    throw new Error(`Extracted archive did not contain runnable ${binName} at ${binPath}`);
  }
  return binPath;
}

export function launchMolForge(args = [], options = {}) {
  const studio = findStudioBinary();
  if (!studio) {
    throw new Error(`MolForge Studio binary not found. Download v${VERSION} from ${RELEASE_URL}`);
  }
  return spawn(studio, args, { stdio: 'inherit', ...options });
}

export function launchServer(args = [], options = {}) {
  const srv = findServerBinary();
  if (!srv) {
    throw new Error(`molforge-server binary not found. Download v${VERSION} from ${RELEASE_URL}`);
  }
  return spawn(srv, args, { stdio: 'inherit', ...options });
}

export async function launchServerAuto(args = [], options = {}) {
  const srv = await ensureServerBinary({ quiet: args.includes('--mcp') });
  return spawn(srv, args, { stdio: 'inherit', ...options });
}

export default {
  VERSION,
  RELEASE_URL,
  getCacheDir,
  findStudioBinary,
  findServerBinary,
  ensureServerBinary,
  launchMolForge,
  launchServer,
  launchServerAuto,
};
