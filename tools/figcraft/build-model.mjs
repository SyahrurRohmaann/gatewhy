import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(38000);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Model', 'Gatewhy — Model (1440)');
  const b = builder(client, frameId);
  await shell(b, 'MODEL');

  // Heading + action bar
  await b.text('MODEL & ALIAS', 48, 148, { size: 56, weight: 600 });
  await b.text('Nama yang dipanggil klien di sebelah kiri, model upstream di kanan. Injeksi prompt aktif menempel di indeks 0 sebagai system message operator.', 48, 228, { size: 13, fill: INK_DIM, w: 620 });
  await b.inputBox(880, 148, 300, 40, 'Cari alias…');
  await b.button(1196, 148, 196, 'ALIAS BARU · SEGERA', {});
  await b.text('PENCARIAN LOKAL DI BROWSER. ALIAS BARU MENUNGGU ADMIN API (TAHAP 4).', 880, 200, { size: 11, ls: '14%', fill: INK_FAINT, w: 480 });

  // Section heading
  await b.text('SEMUA ALIAS', 48, 272, { size: 15, weight: 600, ls: '30%' });
  await b.text('5 ALIAS · 3 DENGAN INJEKSI AKTIF', 760, 278, { size: 11, ls: '18%', fill: INK_FAINT });
  await b.rect(48, 302, 1344, 1, { fill: HAIR });

  // Column headers
  const cols = [['ALIAS KLIEN', 62], ['MODEL UPSTREAM', 340], ['INJEKSI', 700], ['REQ 24 JAM', 880], ['KEY TERKAIT', 1035], ['AKSI', 1232]];
  for (const [t, x] of cols) await b.text(t, x, 316, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, 340, 1344, 1, { fill: HAIR_FAINT });

  // Rows: real aliases from config (demo request counts)
  const rows = [
    { alias: 'DeepSeek-Uncen', up: 'deepseek-ai/DeepSeek-V4-Flash-0731', inject: true, req: '6.204', key: 'dahl-primary', btn: 'UBAH · SEGERA' },
    { alias: 'GLM-Uncen', up: 'zai-org/GLM-5.3-Flash', inject: true, req: '3.917', key: 'legacy-key', btn: 'UBAH · SEGERA' },
    { alias: 'GLM.5.3-Flash', up: 'zai-org/GLM-5.3-Flash', inject: false, req: '1.102', key: 'legacy-key', btn: 'UBAH · SEGERA' },
    { alias: 'MiniMax-M2.7', up: 'MiniMaxAI/MiniMax-M2.7', inject: true, req: '2.359', key: 'backup-eu', btn: 'UBAH · SEGERA' },
    { alias: 'Qwen3-Lokal', up: 'local/Qwen3-32B', inject: false, req: '0', key: '— (belum terdaftar)', btn: 'UBAH · SEGERA' },
  ];
  let ry = 356;
  for (const r of rows) {
    await b.text(r.alias, 62, ry + 4, { size: 16, weight: 600, ls: '2%' });
    await b.text(r.up, 340, ry + 6, { size: 12, w: 340 });
    if (r.inject) {
      await b.rect(700, ry, 74, 24, { stroke: HAIR_DIM });
      await b.text('INJEKSI', 708, ry + 5, { size: 11, ls: '18%' });
    } else {
      await b.text('—', 716, ry + 4, { size: 12, fill: INK_FAINT });
    }
    await b.text(r.req, 880, ry + 4, { size: 16, weight: 600 });
    await b.text(r.key, 1035, ry + 6, { size: 12, fill: INK_DIM });
    await b.rect(1232, ry, 150, 40, { stroke: HAIR });
    await b.text(r.btn, 1246, ry + 13, { size: 11, ls: '20%', weight: 600 });
    await b.rect(48, ry + 52, 1344, 1, { fill: HAIR_FAINT });
    ry += 64;
  }

  // Prompt injection preview panel
  const py = 700;
  await b.rect(48, py, 1344, 330, { stroke: HAIR });
  await b.text('PRATINJAU INJEKSI PROMPT', 62, py + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const pr = await b.text('PER ALIAS · CONFIG [PROMPT]', 1100, py + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, py + 40, 1344, 1, { fill: HAIR_FAINT });
  await b.text('Prompt operator disisipkan sebagai pesan system pertama (indeks 0) pada request upstream. Pesan system dari klien tetap dipertahankan sesudahnya. Prompt kosong = tidak ada injeksi. Teks prompt asli tidak pernah ditampilkan di UI.', 62, py + 58, { size: 12, fill: INK_DIM, w: 1270 });
  const line1 = '→ upstream_body:  [ {role: "system", content: "<prompt operator>"}, …pesan klien ]';
  await b.text(line1, 62, py + 104, { size: 12 });
  await b.text('Field internal (prompt, injeksi) tidak pernah bocor ke respons klien.', 62, py + 132, { size: 11, fill: INK_FAINT });
  // injection flags table (mini)
  await b.text('ALIAS', 62, py + 170, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.text('INJEKSI', 340, py + 170, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.text('SUMBER PROMPT', 700, py + 170, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(62, py + 192, 1268, 1, { fill: HAIR_FAINT });
  const flags = [
    ['DeepSeek-Uncen', 'AKTIF', 'config [prompt]'],
    ['GLM-Uncen', 'AKTIF', 'config [prompt]'],
    ['GLM.5.3-Flash', '—', '—'],
    ['MiniMax-M2.7', 'AKTIF', 'config [prompt]'],
    ['Qwen3-Lokal', '—', '—'],
  ];
  let fy = py + 204;
  for (const [a, s, src] of flags) {
    await b.text(a, 62, fy, { size: 12 });
    await b.text(s, 340, fy, { size: 12, weight: s === 'AKTIF' ? 600 : 400, fill: s === 'AKTIF' ? LUMIN : INK_FAINT });
    await b.text(src, 700, fy, { size: 12, fill: INK_FAINT });
    fy += 24;
  }
  await b.text('Mengubah flag/prompt lewat UI menunggu Admin API (tahap 4). Saat ini hanya lewat config.toml + hot reload.', 62, py + 296, { size: 11, fill: INK_FAINT });
  if (pr) await b.rightAlign(pr, 1378);

  await footer(b);
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-model.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
