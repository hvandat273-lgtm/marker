import { test } from 'node:test';
import assert from 'node:assert/strict';
import { autoTitle, legacyTitle, upgradeTitle } from '../src/conv-title.mjs';

const att = (...names) => names.map((name) => ({ name }));

test('tờ rơi mặt A/B gộp thành một tên, bỏ List YO', () => {
  const a = att('1024号YO202609151800.pdf', '1024_B_日常型版_色校_キレイ.pdf', '1024_A_日常型版_色校_キレイ.pdf', 'image.png');
  assert.equal(autoTitle('kiểm tra tờ rơi theo nghiệp vụ @PROMPT-flyer-business-check.md', a), '1024_日常型版_色校_キレイ.pdf');
});

test('hai bản tờ rơi khác nhau nối bằng +', () => {
  const a = att('1024_A_日常型版_色校_キレイ.pdf', '1024_A_郊外小型版_色校_キレイ.pdf');
  assert.equal(autoTitle('x', a), '1024_日常型版_色校_キレイ.pdf + 1024_郊外小型版_色校_キレイ.pdf');
});

test('tờ rơi không có ký hiệu mặt → giữ nguyên tên file, bỏ List YO', () => {
  const a = att('1123_郊外小型版_再校01_2.pdf', '1123号YO202610221400.pdf', '1123号YO202610121200済.pdf');
  assert.equal(autoTitle('チラシを業務チェックしてください @PROMPT-チラシ業務総合チェック.md', a), '1123_郊外小型版_再校01_2.pdf');
  assert.equal(autoTitle('x', att('1123_A_日常型版_色校_キレイ.pdf', '1123_日常型版_色校_キレイ.pdf')), '1123_日常型版_色校_キレイ.pdf');
});

test('không có tờ rơi → giữ cách cũ', () => {
  assert.equal(autoTitle('hello', []), 'hello');
  assert.equal(autoTitle('xem   List', att('1010号YO202608311200済.pdf')), 'xem List');
});

test('hội thoại cũ: chỉ đổi tên tự đặt, giữ tên người dùng đã sửa', () => {
  const msg = { role: 'user', text: 'kiểm tra tờ rơi theo nghiệp vụ @PROMPT-flyer-business-check.md', attachments: att('1031_A_毎日来店型版_再校_検01.pdf', '1031_B_毎日来店型版_再校_検01.pdf') };
  const auto = { title: legacyTitle(msg.text, msg.attachments), messages: [msg] };
  assert.equal(upgradeTitle(auto), true);
  assert.equal(auto.title, '1031_毎日来店型版_再校_検01.pdf');
  const renamed = { title: '1114号_AB面_日常型版_20261009_01', messages: [msg] };
  assert.equal(upgradeTitle(renamed), false);
  assert.equal(renamed.title, '1114号_AB面_日常型版_20261009_01');
});

// 万代 (kind 'shusei', người dùng 2026-11-17): tên = tờ rơi 表/ウラ gộp, bỏ 修正リスト.
test('万代: tờ rơi _o/_u gộp thành một tên, bỏ 修正リスト', async () => {
  const { autoTitle, upgradeTitle } = await import('../src/conv-title.mjs');
  const att = [{ name: 'A_36w_AB_AA_o.pdf' }, { name: 'A_36w_AB_AA_u.pdf' }, { name: '36w_A_ラフリスト_1006.pdf' }];
  assert.equal(autoTitle('Kiểm tờ rơi với 修正リスト', att, 'shusei'), 'A_36w_AB_AA.pdf');
  assert.equal(autoTitle('', [{ name: 'A_36w_CD_AA_o.pdf' }, { name: 'A_36w_AB_AA_u.pdf' }], 'shusei'), 'A_36w_CD_AA.pdf + A_36w_AB_AA.pdf');
  assert.equal(autoTitle('', [{ name: '38w_表.pdf' }, { name: '38w_ウラ.pdf' }], 'shusei'), '38w.pdf');
  // Chỉ có 修正リスト → giữ cách cũ.
  assert.equal(autoTitle('Kiểm tờ rơi với 修正リスト', [{ name: '36w_A_ラフリスト_1006.pdf' }], 'shusei'), 'Kiểm tờ rơi với 修正リスト');
  // York không đổi.
  assert.equal(autoTitle('x', att), 'x');
  // Hội thoại 万代 đã lưu tên chức năng → đổi sang tên tờ rơi; tên người dùng tự sửa giữ nguyên.
  const conv = { kind: 'shusei', title: 'Kiểm tờ rơi với 修正リスト', messages: [{ role: 'user', text: '', feature: { label: 'Kiểm tờ rơi với 修正リスト' }, attachments: att }] };
  assert.equal(upgradeTitle(conv), true);
  assert.equal(conv.title, 'A_36w_AB_AA.pdf');
  const mine = { kind: 'shusei', title: 'tên của tôi', messages: [{ role: 'user', text: '', feature: { label: 'Kiểm tờ rơi với 修正リスト' }, attachments: att }] };
  assert.equal(upgradeTitle(mine), false);
  assert.equal(mine.title, 'tên của tôi');
});
