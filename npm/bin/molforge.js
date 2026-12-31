#!/usr/bin/env node

import process from 'node:process';
import {
  VERSION,
  RELEASE_URL,
  getCacheDir,
  findStudioBinary,
  findServerBinary,
  ensureServerBinary,
  launchMolForge,
  launchServerAuto,
} from '../index.js';

const args = process.argv.slice(2);

if (args.includes('--version') || args.includes('-v')) {
  console.log(`@yangdw2024/molforge v${VERSION}`);
  process.exit(0);
}

if (args.includes('--help') || args.includes('-h')) {
  console.log(`MolForge Studio v${VERSION} CLI & MCP wrapper

Usage:
  molforge [options] [args...]

Options:
  -v, --version   Show version
  --status        Show detected desktop/server binary paths & cache dir
  --server        Launch headless Rust molforge-server (:18765), auto-downloading if missing
  --mcp           Launch native stdio JSON-RPC 2.0 MCP Server (16 OPV/molecular tools)
  --download      Pre-download and SHA-256 verify molforge-server into local cache
  -h, --help      Show help

Releases:
  ${RELEASE_URL}`);
  process.exit(0);
}

if (args.includes('--status')) {
  console.log(
    JSON.stringify(
      {
        version: VERSION,
        studioBin: findStudioBinary(),
        serverBin: findServerBinary(),
        cacheDir: getCacheDir(),
        releases: RELEASE_URL,
      },
      null,
      2
    )
  );
  process.exit(0);
}

async function main() {
  if (args.includes('--download')) {
    const bin = await ensureServerBinary({ quiet: false });
    console.log(`Ready: ${bin}`);
    process.exit(0);
  }

  const isMcp = args[0] === '--mcp' || args[0] === 'mcp';
  const isServer = args[0] === '--server' || args[0] === 'server';

  let child;
  if (isMcp) {
    child = await launchServerAuto(['--mcp', ...args.slice(1)]);
  } else if (isServer) {
    child = await launchServerAuto(args.slice(1));
  } else {
    child = launchMolForge(args);
  }

  child.on('exit', (code, signal) => {
    if (signal) process.kill(process.pid, signal);
    else process.exit(code ?? 0);
  });
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
