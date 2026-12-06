import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(63000);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Realtime', 'Gatewhy — Realtime (1440)');
  const b = builder(client, frameId);
  await shell(b, 'MODEL', { aggregate: true });

  await b.text('Realtime', 48, 148, { size: 56, weight: 600 });
  await b.text('Sesi suara hidup lewat satu soket. Gateway memilih deployment dan satu kunci untuk seluruh sesi, lalu meneruskan frame apa adanya dua arah.', 48, 228, { size: 13, fill: INK_DIM, w: 760 });
  await b.text('TAHAP 7D · GET /v1/REALTIME?MODEL=<ALIAS> · OPENAI-COMPATIBLE SAJA', 48, 292, { size: 11, ls: '18%', fill: INK_FAINT });

  // ---- live sessions table ----
  await b.text('SESI LANGSUNG', 48, 338, { size: 15, weight: 600, ls: '24%' });
  await b.text('SATU KEY PER SESI — STICKY, TANPA FALLBACK TENGAH SESI', 880, 342, { size: 11, ls: '16%', fill: INK_FAINT });
  let y = 378;
  const cols = [['SESI', 62], ['ALIAS → UPSTREAM', 320], ['KEY', 640], ['DURASI', 800], ['EVENT', 960], ['STATUS', 1180]];
  for (const [t, x] of cols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, y + 22, 1344, 1, { fill: HAIR });
  y += 34;
  const sessions = [
    { id: 'rt_8f2c…', route: 'live → gpt-realtime', key: 'dahl-primary', dur: '04:12', ev: 'response.done ×3', st: 'TERHUBUNG', on: true },
    { id: 'rt_51ab…', route: 'voice → gpt-realtime-mini', key: 'backup-eu', dur: '01:47', ev: 'audio.buffer ×12', st: 'TERHUBUNG', on: true },
    { id: 'rt_77d0…', route: 'live → gpt-realtime', key: 'legacy-key', dur: '00:58', ev: '—', st: 'HANDSHAKE GAGAL', on: false },
  ];
  for (const s of sessions) {
    const fg = s.on ? LUMIN : INK_FAINT;
    await b.text(s.id, 62, y + 3, { size: 14, weight: 600, ls: '2%', fill: fg });
    await b.text(s.route, 320, y + 5, { size: 12, fill: fg });
    await b.text(s.key, 640, y + 5, { size: 12, fill: fg });
    await b.text(s.dur, 800, y + 5, { size: 12, fill: fg });
    await b.text(s.ev, 960, y + 5, { size: 12, fill: fg });
    await b.text(s.st, 1180, y + 5, { size: 12, fill: fg });
    await b.rect(48, y + 36, 1344, 1, { fill: HAIR_FAINT });
    y += 52;
  }

  // ---- how a session is born ----
  y += 18;
  await b.rect(48, y, 1344, 228, { stroke: HAIR });
  await b.text('BAGAIMANA SESI DIBUKA', 62, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const sr = await b.text('TANPA TRANSLASI EVENT', 1210, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, y + 40, 1344, 1, { fill: HAIR_FAINT });
  const steps = [
    ['1 · Upgrade + auth', 'Bearer gateway key; allowlist model klien dan per-alias berlaku sama seperti HTTP'],
    ['2 · Pilih deployment', 'deployment OpenAI-compatible pertama yang eligible menurut strategi alias'],
    ['3 · Satu kunci, satu sesi', 'key terpilih mengautentikasi koneksi upstream; permit pool hidup selama sesi'],
    ['Usage dari event', 'response.done membawa response.usage — dicatat sekali per event, key_name = key sesi'],
  ];
  let sy = y + 58;
  for (const [k, v] of steps) {
    await b.text(k, 62, sy, { size: 12, ls: '8%', fill: INK_DIM });
    await b.text(v, 360, sy, { size: 12 });
    sy += 28;
  }
  await b.text('Frame teks/biner diteruskan apa adanya. Putus di satu sisi menutup sisi lain. URL upstream: {base_url}/v1/realtime?model=<upstream>.', 62, y + 196, { size: 11, fill: INK_FAINT, w: 1280 });
  if (sr) await b.rightAlign(sr, 1378);
  y += 228 + 36;

  // ---- endpoint contract ----
  await b.text('KONTRAK ENDPOINT', 48, y, { size: 15, weight: 600, ls: '24%' });
  y += 36;
  const contract = [
    ['401', 'invalid_api_key', 'tanpa / dengan Bearer salah — ditolak sebelum upgrade'],
    ['400', 'unknown_model_alias', 'model pada query tidak ter-resolve ke alias mana pun'],
    ['400', 'realtime_not_supported', 'alias hanya punya deployment non-OpenAI (anthropic/gemini/bedrock)'],
    ['403', 'model_not_allowed', 'identitas di luar allowlist klien atau allowlist per-alias'],
  ];
  for (const [code, name, desc] of contract) {
    await b.text(code, 62, y + 2, { size: 12, weight: 600, ls: '14%' });
    await b.text(name, 160, y + 2, { size: 12 });
    await b.text(desc, 520, y + 2, { size: 12, fill: INK_DIM });
    await b.rect(48, y + 26, 1344, 1, { fill: HAIR_FAINT });
    y += 38;
  }

  await footer(b, 'MOCKUP · REALTIME WEBSOCKET (TAHAP 7D). SEMUA ANGKA DATA DEMO; FRAME DITERUSKAN APA ADANYA.');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-realtime.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
