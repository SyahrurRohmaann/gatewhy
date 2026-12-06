import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(41000);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Log', 'Gatewhy — Log (1440)');
  const b = builder(client, frameId);
  await shell(b, 'LOG');

  // Heading + actions
  await b.text('LOG KEJADIAN', 48, 148, { size: 56, weight: 600 });
  await b.text('Semua yang terjadi di gateway, apa adanya: status upstream, cooldown, retire, reload config. Baca urutannya, bukan warnanya.', 48, 228, { size: 13, fill: INK_DIM, w: 620 });
  await b.inputBox(880, 148, 300, 40, 'Cari teks kejadian…');
  await b.button(1196, 148, 196, 'EKSPOR · SEGERA', {});

  // Filter bar
  await b.text('FILTER', 48, 296, { size: 11, ls: '24%', fill: INK_FAINT });
  const filters = [
    ['SEMUA', true],
    ['429 / COOLDOWN', false],
    ['401-403 / RETIRE', false],
    ['RELOAD', false],
    ['PROBE', false],
    ['ERROR', false],
  ];
  let fx = 48;
  for (const [label, active] of filters) {
    const w = 30 + label.length * 9;
    await b.rect(fx, 318, w, 34, { stroke: HAIR_DIM, fill: active ? LUMIN : VOID });
    await b.text(label, fx + 14, 328, { size: 11, ls: '16%', weight: 600, fill: active ? VOID : LUMIN });
    fx += w + 10;
  }
  await b.text('RENTANG: 24 JAM TERAKHIR', 880, 306, { size: 11, ls: '18%', fill: INK_FAINT });
  await b.text('Log di halaman ini data demo. Sumber produksi: tracing terstruktur (tahap 1).', 880, 332, { size: 11, fill: INK_FAINT, w: 480 });

  // Section heading + rule
  await b.text('KEJADIAN', 48, 392, { size: 15, weight: 600, ls: '30%' });
  await b.text('TERBARU DI ATAS · 1.248 KEJADIAN', 760, 398, { size: 11, ls: '18%', fill: INK_FAINT });
  await b.rect(48, 422, 1344, 1, { fill: HAIR });

  // Column headers
  const cols = [['WAKTU (UTC)', 62], ['TAG', 196], ['KEY / SUMBER', 340], ['KEJADIAN', 560], ['REQUEST ID', 1196]];
  for (const [t, x] of cols) await b.text(t, x, 436, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, 460, 1344, 1, { fill: HAIR_FAINT });

  // Log rows (demo data consistent with homepage)
  const logs = [
    ['09:41:07', '429', 'backup-eu', 'backup-eu masuk cooldown 60 dtk (naik tangga) — request dialihkan ke dahl-primary', 'req_8f3ac21e'],
    ['09:38:52', '401', 'legacy-key', 'legacy-key retire 30 mnt, error asli diteruskan ke klien', 'req_8f39b04d'],
    ['09:31:10', 'RELOAD', 'config', 'config.toml valid: pool dibangun ulang, state cooldown direset', '—'],
    ['09:12:44', 'PROBE', 'dahl-primary', 'dahl-primary kembali aktif setelah jendela cooldown lewat', '—'],
    ['09:12:31', '429', 'backup-eu', 'upstream membalas 429 · attempt 1/3 gagal, retry ke key lain', 'req_8f2e77a0'],
    ['09:04:02', '200', 'dahl-primary', 'request selesai · stream ditutup normal · 2.148 request/24 jam', 'req_8f2c19bb'],
    ['08:57:19', 'RELOAD', 'config', 'config.toml berubah: 1 alias ditambah, prompt injeksi diperbarui', '—'],
  ];
  let ly = 476;
  for (const [time, tag, src, text, req] of logs) {
    await b.text(time, 62, ly, { size: 12, fill: INK_FAINT });
    await b.text(tag, 196, ly, { size: 12, weight: 600 });
    await b.text(src, 340, ly, { size: 12 });
    await b.text(text, 560, ly, { size: 12, w: 610 });
    await b.text(req, 1196, ly, { size: 11, ls: '10%', fill: INK_FAINT });
    await b.rect(48, ly + 20, 1344, 1, { fill: HAIR_FAINT });
    ly += 34;
  }

  // Request detail preview panel
  const dy = ly + 24;
  await b.rect(48, dy, 1344, 252, { stroke: HAIR });
  await b.text('DETAIL REQUEST (PRATINJAU)', 62, dy + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const dr = await b.text('REQ_8F3AC21E', 1200, dy + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, dy + 40, 1344, 1, { fill: HAIR_FAINT });
  const kv = [
    ['Waktu', '09:41:07 UTC'],
    ['Endpoint', 'POST /v1/chat/completions'],
    ['Alias → upstream', 'MiniMax-M2.7 → MiniMaxAI/MiniMax-M2.7'],
    ['Key terpilih', 'backup-eu (attempt 1 · bobot 2)'],
    ['Hasil', '429 upstream · cooldown 60 dtk · dialihkan ke dahl-primary'],
    ['Usage', 'tidak tercatat (stream terputus) · tahap 1 mencatat token'],
  ];
  let ky = dy + 58;
  for (const [k, v] of kv) {
    await b.text(k, 62, ky, { size: 12, ls: '14%', fill: INK_DIM });
    await b.text(v, 340, ky, { size: 12, weight: 600 });
    ky += 26;
  }
  await b.text('Body request/response tidak pernah ditampilkan utuh di UI. Detail penuh menunggu tracing terstruktur + request ID (tahap 1).', 62, dy + 222, { size: 11, fill: INK_FAINT });
  if (dr) await b.rightAlign(dr, 1378);

  await footer(b, 'SEMUA BARIS DI HALAMAN INI DATA DEMO. LOG PRODUKSI DARI TRACING TERSTRUKTUR (TAHAP 1).');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-log.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
