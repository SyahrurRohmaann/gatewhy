import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(62500);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Semantic Cache', 'Gatewhy — Semantic Cache (1440)');
  const b = builder(client, frameId);
  await shell(b, 'MODEL', { aggregate: true });

  await b.text('Semantic Cache', 48, 148, { size: 56, weight: 600 });
  await b.text('Pertanyaan yang maknanya sama tidak perlu dipanggil dua kali. Cache terpartisi per client dan alias — jawaban tidak pernah menyeberang client.', 48, 228, { size: 13, fill: INK_DIM, w: 760 });
  await b.text('TAHAP 7C · COSINE ≥ AMBANG ALIAS · EMBEDDING VIA DEPLOYMENT OPENAI-COMPATIBLE', 48, 292, { size: 11, ls: '18%', fill: INK_FAINT });

  // ---- per-alias settings table ----
  await b.text('PENGATURAN PER ALIAS', 48, 338, { size: 15, weight: 600, ls: '24%' });
  await b.text('DEFAULT: SIMILARITY 0.95 · TTL 3600 DTK', 880, 342, { size: 11, ls: '16%', fill: INK_FAINT });
  let y = 378;
  const cols = [['ALIAS', 62], ['STATUS', 300], ['MODEL EMBEDDING', 520], ['AMBANG', 800], ['TTL', 980], ['ENTRI (CLIENT INI)', 1120]];
  for (const [t, x] of cols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, y + 22, 1344, 1, { fill: HAIR });
  y += 34;
  const rows = [
    { a: 'fast', s: 'AKTIF', sOn: true, m: 'text-embedding-3-small', t: '0.95', ttl: '3600', n: '128' },
    { a: 'support-indo', s: 'AKTIF', sOn: true, m: 'text-embedding-3-small', t: '0.92', ttl: '86400', n: '2.047' },
    { a: 'guarded', s: 'AKTIF', sOn: true, m: 'text-embedding-3-large', t: '0.98', ttl: '900', n: '17' },
    { a: 'legacy-on', s: 'MATI', sOn: false, m: '—', t: '—', ttl: '—', n: '0' },
    { a: 'deepseek-uncen', s: 'MATI', sOn: false, m: '—', t: '—', ttl: '—', n: '0' },
  ];
  for (const r of rows) {
    const fg = r.sOn ? LUMIN : INK_FAINT;
    await b.text(r.a, 62, y + 3, { size: 15, weight: 600, ls: '2%', fill: fg });
    await b.text(r.s, 300, y + 5, { size: 12, weight: r.sOn ? 600 : 400, fill: fg });
    await b.text(r.m, 520, y + 5, { size: 12, fill: fg });
    await b.text(r.t, 800, y + 5, { size: 12, fill: fg });
    await b.text(r.ttl, 980, y + 5, { size: 12, fill: fg });
    await b.text(r.n, 1120, y + 5, { size: 12, fill: r.sOn ? LUMIN : INK_FAINT });
    await b.rect(48, y + 36, 1344, 1, { fill: HAIR_FAINT });
    y += 52;
  }

  // ---- how it decides ----
  y += 18;
  await b.rect(48, y, 1344, 228, { stroke: HAIR });
  await b.text('BAGAIMANA HIT DIPUTUSKAN', 62, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const sr = await b.text('PER-CLIENT SAJA', 1210, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, y + 40, 1344, 1, { fill: HAIR_FAINT });
  const steps = [
    ['1 · Embed pertanyaan', 'POST {base_url}/v1/embeddings lewat deployment OpenAI-compatible pertama; key dari pool-nya'],
    ['2 · Cosine ≥ ambang', 'vektor ternormalisasi; skor terbaik dalam partisi (identitas × alias) diambil'],
    ['3 · Hit → replay', 'header x-semantic-cache: HIT; chat upstream tidak dipanggil; usage dicatat sebagai semantic-cache'],
    ['Lewati senyap', 'streaming, tools, dan konten non-teks tidak pernah di-embed; gagal embedding = jalur normal'],
  ];
  let sy = y + 58;
  for (const [k, v] of steps) {
    await b.text(k, 62, sy, { size: 12, ls: '8%', fill: INK_DIM });
    await b.text(v, 360, sy, { size: 12 });
    sy += 28;
  }
  await b.text('Teks yang di-embed: seluruh percakapan teks murni (label role), maksimal 8.000 karakter. Jawaban tersimpan persis seperti dikirim ke klien; entri kedaluwarsa dibuang saat teramati.', 62, y + 196, { size: 11, fill: INK_FAINT, w: 1280 });
  if (sr) await b.rightAlign(sr, 1378);
  y += 228 + 36;

  // ---- recent decisions log ----
  await b.text('KEPUTUSAN TERAKHIR', 48, y, { size: 15, weight: 600, ls: '24%' });
  await b.text('DEMO · TANPA-state PENUH DEMO', 880, y + 4, { size: 11, ls: '16%', fill: INK_FAINT });
  y += 36;
  const logs = [
    ['10:02:11', 'HIT', 'fast · master — “ibu kota Prancis?” ≈ tersimpan (cosine 0.99)'],
    ['10:02:40', 'MISS', 'fast · master — “quantum chromodynamics” di bawah ambang 0.95'],
    ['10:03:02', 'LEWATI', 'fast · stream:true — streaming tidak di-embed, relay live'],
    ['10:03:19', 'HIT', 'support-indo · member1 — partisi sendiri, bukan milik master'],
  ];
  for (const [t, tag, msg] of logs) {
    await b.text(t, 62, y + 2, { size: 12, fill: INK_FAINT });
    await b.text(tag, 220, y + 2, { size: 12, weight: 600, ls: '14%' });
    await b.text(msg, 360, y + 2, { size: 12, fill: INK_DIM });
    await b.rect(48, y + 26, 1344, 1, { fill: HAIR_FAINT });
    y += 38;
  }

  await footer(b, 'MOCKUP · SEMANTIC CACHE PER-CLIENT (TAHAP 7C). SEMUA ANGKA DATA DEMO.');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-semantic.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
