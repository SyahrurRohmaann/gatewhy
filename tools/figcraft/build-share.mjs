import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(63500);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Share', 'Gatewhy — Share (1440)');
  const b = builder(client, frameId);
  await shell(b, 'PENGATURAN', { aggregate: true });

  await b.text('Share', 48, 148, { size: 56, weight: 600 });
  await b.text('Combo konfigurasi yang dibagikan internal sebagai snapshot bebas-secret. Hanya admin yang membuat dan mencabut; snapshot tidak berubah saat config berubah, dan tetap berlaku setelah restart.', 48, 228, { size: 13, fill: INK_DIM, w: 800 });
  await b.text('TAHAP 7E · SATU FILE JSON PER SHARE DI [SHARE].DATA_DIR · ID 128-BIT ACAK', 48, 292, { size: 11, ls: '18%', fill: INK_FAINT });

  // ---- shares list ----
  await b.text('SHARE AKTIF', 48, 338, { size: 15, weight: 600, ls: '24%' });
  await b.text('HANYA ADMIN YANG MEMBUAT · BACA BUTUH AUTH GATEWAY', 880, 342, { size: 11, ls: '16%', fill: INK_FAINT });
  let y = 378;
  const cols = [['JUDUL / ID', 62], ['ALIAS', 420], ['DIBUAT OLEH', 760], ['KEDALUWARSA', 940], ['AKSI', 1232]];
  for (const [t, x] of cols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, y + 22, 1344, 1, { fill: HAIR });
  y += 34;
  const shares = [
    { t: 'Team combo', id: 'b9c0a906…2f2c', a: 'fast · other', by: 'master', exp: 'tidak pernah', on: true },
    { t: 'Audit Q4 — profil model', id: '51ab77d0…09e1', a: 'deepseek-uncen', by: 'admin-rian', exp: '2026-09-30', on: true },
    { t: 'Cadangan lama', id: '77d0c31e…44aa', a: 'legacy-on', by: 'master', exp: '2025-01-01 (lewat)', on: false },
  ];
  for (const s of shares) {
    const fg = s.on ? LUMIN : INK_FAINT;
    await b.text(s.t, 62, y + 3, { size: 15, weight: 600, ls: '2%', fill: fg });
    await b.text(s.id, 62, y + 21, { size: 11, fill: INK_FAINT });
    await b.text(s.a, 420, y + 5, { size: 12, fill: fg });
    await b.text(s.by, 760, y + 5, { size: 12, fill: fg });
    await b.text(s.exp, 940, y + 5, { size: 12, fill: fg });
    await b.rect(1232, y - 2, 150, 36, { stroke: HAIR });
    await b.text(s.on ? 'CABUT · SEGERA' : 'KEDALUWARSA', 1246, y + 9, { size: 11, ls: '18%', weight: 600, fill: fg });
    await b.rect(48, y + 40, 1344, 1, { fill: HAIR_FAINT });
    y += 58;
  }

  // ---- create form (preview) ----
  y += 18;
  await b.rect(48, y, 1344, 196, { stroke: HAIR });
  await b.text('BUAT SHARE BARU (PRATINJAU · MENUNGGU ADMIN API)', 62, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const sr = await b.text('ADMIN SAJA', 1210, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, y + 40, 1344, 1, { fill: HAIR_FAINT });
  await b.text('Judul', 62, y + 62, { size: 11, ls: '18%', fill: INK_DIM });
  await b.inputBox(62, y + 82, 560, 40, 'mis. Team combo', null);
  await b.text('Alias (pisahkan koma)', 680, y + 62, { size: 11, ls: '18%', fill: INK_DIM });
  await b.inputBox(680, y + 82, 420, 40, 'fast, guarded', null);
  await b.button(1160, y + 82, 210, 'BUAT SHARE · SEGERA', {});
  await b.text('Snapshot tidak pernah memuat API key, token, atau prompt operator. Nama alias tak dikenal → 400 unknown_alias, tanpa menulis apa pun.', 62, y + 140, { size: 11, fill: INK_FAINT, w: 1280 });
  await b.text('Berlaku abadi bila expires_in_days tidak diisi; kedaluwarsa dan pencabutan sama-sama menjawab 404 pada baca.', 62, y + 162, { size: 11, fill: INK_FAINT, w: 1280 });
  if (sr) await b.rightAlign(sr, 1378);
  y += 196 + 36;

  // ---- read page preview (what /share/{id} renders) ----
  await b.text('HALAMAN BACA — /share/{id}', 48, y, { size: 15, weight: 600, ls: '24%' });
  await b.text('READ-ONLY · ?FORMAT=JSON UNTUK SNAPSHOT', 880, y + 4, { size: 11, ls: '16%', fill: INK_FAINT });
  y += 36;
  await b.rect(48, y, 1344, 240, { stroke: HAIR });
  await b.text('Team combo', 62, y + 16, { size: 22, weight: 600 });
  await b.text('Created by master · read-only snapshot (no secrets)', 62, y + 50, { size: 12, fill: INK_DIM });
  const rcols = [['ALIAS', 62], ['PROVIDER', 300], ['UPSTREAM MODEL', 460], ['BASE URL', 760], ['DEPLOYMENTS', 1060], ['STRATEGY', 1252]];
  for (const [t, x] of rcols) await b.text(t, x, y + 86, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(62, y + 108, 1316, 1, { fill: HAIR_FAINT });
  const readRows = [
    ['fast', '—', 'gpt-x-big', 'https://api.example.com', 'main (w=1)', 'weighted'],
    ['other', '—', 'gpt-y', 'https://upstream-disc…', 'default (w=1)', 'weighted'],
  ];
  let ry = y + 122;
  for (const r of readRows) {
    await b.text(r[0], 62, ry, { size: 14, weight: 600, ls: '2%' });
    await b.text(r[1], 300, ry + 2, { size: 12, fill: INK_DIM });
    await b.text(r[2], 460, ry + 2, { size: 12 });
    await b.text(r[3], 760, ry + 2, { size: 12, fill: INK_DIM });
    await b.text(r[4], 1060, ry + 2, { size: 12 });
    await b.text(r[5], 1252, ry + 2, { size: 12, fill: INK_DIM });
    ry += 34;
  }
  await b.text('Snapshot immutable: mengubah config setelah share dibuat tidak mengubah halaman ini.', 62, y + 208, { size: 11, fill: INK_FAINT });

  await footer(b, 'MOCKUP · SHARE PERSISTEN (TAHAP 7E). SEMUA NAMA/ANGKA DATA DEMO; TIDAK ADA SECRET DI MANA PUN.');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-share.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
