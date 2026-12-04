// Toàn bộ chữ hiển thị (日本語 / Tiếng Việt). Sửa chữ ở đây rồi chạy `npm run build`.

export const UI = {
  subtitle: { ja: 'エコシステム 3Dガイド', vi: 'Sơ đồ 3D hệ sinh thái' },
  subtitle2d: { ja: 'エコシステム 2Dフロー図', vi: 'Sơ đồ 2D hệ sinh thái' },
  auto: { ja: '自動再生', vi: 'Tự chạy' },
  prev: { ja: '前へ', vi: 'Trước' },
  next: { ja: '次へ', vi: 'Tiếp' },
  full: { ja: '全画面', vi: 'Toàn màn hình' },
  overview: { ja: '全体を見る', vi: 'Tổng quan' },
  overviewSub: { ja: '1つの入口、3つの仕事', vi: 'Một cửa vào, ba công việc' },
  hint: {
    ja: 'ドラッグで回転 ・ ホイールで拡大 ・ 設備をクリックで説明',
    vi: 'Kéo để xoay · cuộn để phóng to · bấm vào trạm để xem giải thích',
  },
  hint2d: {
    ja: 'ドラッグで移動 ・ ホイールで拡大 ・ ステップをクリックで説明',
    vi: 'Kéo để di chuyển · cuộn để phóng to · bấm vào một bước để xem giải thích',
  },
  view: { ja: '表示の切り替え', vi: 'Kiểu hiển thị' },
  zoomFit: { ja: '全体を表示', vi: 'Vừa màn hình' },
  zoomIn: { ja: '拡大', vi: 'Phóng to' },
  zoomOut: { ja: '縮小', vi: 'Thu nhỏ' },
  no3d: { ja: 'このブラウザでは3D表示が使えないため、2Dで表示しています。', vi: 'Trình duyệt này không hiển thị được 3D nên đang dùng sơ đồ 2D.' },
  hubLabel: { ja: 'Marker（チャット画面）', vi: 'Marker (màn hình chat)' },
  reportTitle: { ja: 'チェック結果', vi: 'Kết quả kiểm tra' },
  front: { ja: '表', vi: 'Mặt trước' },
  back: { ja: 'ウラ', vi: 'Mặt sau' },
  notPosted: { ja: '非掲載', vi: 'Không đăng' },
  nogl: {
    ja: 'このブラウザでは3D表示（WebGL）が使えません。',
    vi: 'Trình duyệt này không hiển thị được 3D (WebGL).',
  },
  roles: {
    hub: { ja: 'Marker', vi: 'Marker' },
    user: { ja: '担当者の操作', vi: 'Người phụ trách thao tác' },
    prog: { ja: 'プログラムが処理', vi: 'Chương trình xử lý' },
    ai: { ja: 'AIが確認', vi: 'AI kiểm chứng' },
    out: { ja: '結果', vi: 'Kết quả' },
  },
};

// Chữ riêng của sơ đồ 2D (nhãn ngắn dưới nơ-ron, tên các lớp, chú giải)
export const D2 = {
  hubSub: { ja: 'チャット画面', vi: 'Màn hình chat' },
  endSub: { ja: '結果を表示', vi: 'Hiện kết quả' },
  attach: { ja: 'ファイルを添付', vi: 'Đính kèm file' },
  legend: { ja: '凡例', vi: 'Chú giải' },
  running: { ja: '実行中', vi: 'Đang chạy' },
  done: { ja: '完了', vi: 'Đã xong' },
  signal: { ja: 'データの流れ', vi: 'Dữ liệu đang truyền' },
  crop: { ja: '切り抜き画像', vi: 'Ảnh cắt tờ rơi' },
  role: {
    user: { ja: '担当者', vi: 'Người phụ trách' },
    prog: { ja: 'プログラム', vi: 'Chương trình' },
    ai: { ja: 'AI', vi: 'AI' },
    out: { ja: '結果', vi: 'Kết quả' },
  },
  // file người phụ trách đính kèm ở bước đầu, theo id của hệ thống
  files: {
    york: { ja: '商品List ＋ 校正チラシ', vi: 'List sản phẩm + tờ rơi in thử' },
    mandai: { ja: '修正リスト ＋ チラシ表・ウラ', vi: '修正リスト + tờ rơi 2 mặt' },
    list: { ja: 'その号のList', vi: 'List của một kỳ' },
  },
};

// 5 mục của báo cáo kiểm tờ rơi (5 màu đã duyệt)
export const REPORT5 = [
  { n: '①', c: '#f28c28', ja: '掲載漏れ', vi: 'Thiếu đăng', v: 0.24 },
  { n: '②', c: '#e2b007', ja: '要確認', vi: 'Cần xác nhận', v: 0.36 },
  { n: '③', c: '#7d89a6', ja: '画像未配置', vi: 'Chưa đặt ảnh', v: 0.12 },
  { n: '④', c: '#e5484d', ja: '誤掲載・重複掲載', vi: 'Đăng nhầm · đăng trùng', v: 0.18 },
  { n: '⑤', c: '#2eaa6a', ja: '問題なし', vi: 'Không có vấn đề', v: 0.92 },
];

// 3 loại dòng của 掲載商品リスト
export const LIST3 = [
  { c: '#cfe8bd', ja: '追加', vi: 'Thêm mới (追加)' },
  { c: '#ffe9a8', ja: '変更', vi: 'Thay đổi (変更)' },
  { c: '#dcdfe6', ja: '削除', vi: 'Đã xoá (削除)' },
];

export const OVERVIEW = [
  {
    role: 'hub',
    title: { ja: 'Marker エコシステム', vi: 'Hệ sinh thái Marker' },
    body: {
      ja: 'チラシ制作のチェック作業を助ける3つの仕組みが、Markerという1つの画面につながっています。色の付いた3本のラインが、それぞれの仕事の流れです。',
      vi: 'Ba hệ thống hỗ trợ việc kiểm tra khi làm tờ rơi đều nối vào một màn hình duy nhất là Marker. Ba dây chuyền ba màu là luồng chạy của từng công việc.',
    },
  },
  {
    role: 'hub',
    title: { ja: '入口はチャット画面', vi: 'Cửa vào là màn hình chat' },
    body: {
      ja: '担当者はMarkerを開き、ファイルを添付して仕事を選ぶだけ。あとはAIとチェックプログラムが動き、結果がこの画面に戻ってきます。',
      vi: 'Người phụ trách mở Marker, đính kèm file và chọn công việc. Phần còn lại do AI và chương trình kiểm tra thực hiện, kết quả quay về chính màn hình này.',
    },
  },
];

export const SYSTEMS = [
  {
    id: 'york',
    color: '#2f6fed',
    client: 'York',
    name: { ja: 'チラシ業務チェック', vi: 'Kiểm tra tờ rơi theo nghiệp vụ' },
    sub: { ja: '商品Listとチラシを照らし合わせる', vi: 'Đối chiếu List sản phẩm với tờ rơi' },
    stations: [
      { kind: 'readList', label: { ja: 'Listを読む', vi: 'Đọc List' } },
      { kind: 'readFlyer', label: { ja: 'チラシを読む', vi: 'Đọc tờ rơi' } },
      { kind: 'match', label: { ja: '双方向照合', vi: 'Đối chiếu hai chiều' } },
      { kind: 'ai', label: { ja: 'AI確認', vi: 'AI kiểm chứng' } },
      { kind: 'report', label: { ja: '5色レポート', vi: 'Báo cáo 5 màu' } },
    ],
    payloads: [['list', 'list2', 'flyer'], ['need', 'flyer'], ['need', 'cells'], ['rowsQ'], ['rowsOK']],
    steps: [
      {
        role: 'user',
        title: { ja: 'ファイルを添付する', vi: 'Đính kèm file' },
        body: {
          ja: '担当者が「商品List（PDF）」と「校正チラシ（PDF）」をMarkerに入れて、「チラシ業務チェック」を選びます。',
          vi: 'Người phụ trách đưa “List sản phẩm (PDF)” và “bản in thử tờ rơi (PDF)” vào Marker rồi chọn “Kiểm tra tờ rơi theo nghiệp vụ”.',
        },
      },
      {
        role: 'prog',
        title: { ja: 'Listを読み、最新版にまとめる', vi: 'Đọc List, gộp về bản mới nhất' },
        body: {
          ja: 'Listの全ページを読み取ります。修正版が届いたら新しい方を採用。Listは号ごとに保存されるので、次回は新しいListだけ送れば足ります。ここで「掲載すべき商品」をしぼり込みます。',
          vi: 'Chương trình đọc mọi trang List. Có bản sửa thì lấy bản mới hơn. List được lưu theo từng kỳ (号), lần sau chỉ cần gửi List mới. Ở bước này lọc ra “những sản phẩm bắt buộc phải đăng”.',
        },
      },
      {
        role: 'prog',
        title: { ja: 'チラシを商品枠に分ける', vi: 'Tách tờ rơi thành từng ô sản phẩm' },
        body: {
          ja: 'チラシの表・ウラを読み取り、商品ごとに「名前・価格・写真」の枠に切り分けます。',
          vi: 'Đọc mặt trước và mặt sau của tờ rơi, cắt thành từng ô “tên – giá – ảnh” cho mỗi sản phẩm.',
        },
      },
      {
        role: 'prog',
        title: { ja: '双方向で照合する', vi: 'Đối chiếu hai chiều' },
        body: {
          ja: 'List→チラシ：載せるべき商品が抜けていないか。チラシ→List：載せてはいけない商品や重複がないか。両方向から確認します。',
          vi: 'List → tờ rơi: sản phẩm phải đăng có bị thiếu không. Tờ rơi → List: có sản phẩm đăng nhầm hay đăng trùng không. Kiểm từ cả hai phía.',
        },
      },
      {
        role: 'ai',
        title: { ja: 'AIが目で確かめる', vi: 'AI nhìn lại bằng “mắt”' },
        body: {
          ja: 'プログラムだけでは判断しきれない行は、AIがチラシの切り抜き画像を見て、人のように確認します。',
          vi: 'Những dòng chương trình chưa chắc chắn, AI xem ảnh cắt từ tờ rơi và kiểm lại như một người kiểm tra.',
        },
      },
      {
        role: 'out',
        legend: 'report5',
        title: { ja: '5色のレポート', vi: 'Báo cáo 5 màu' },
        body: {
          ja: '結果は5つの項目に色分けされ、レポートになってMarkerの画面に戻ります。',
          vi: 'Kết quả được chia thành 5 mục theo màu, thành báo cáo và quay về màn hình Marker.',
        },
      },
    ],
  },
  {
    id: 'mandai',
    color: '#ee5f33',
    client: '万代',
    name: { ja: '修正リストチェック', vi: 'Kiểm tờ rơi với 修正リスト' },
    sub: { ja: '週ごとの修正リストでチラシを点検', vi: 'Kiểm tờ rơi theo danh sách sửa của từng tuần' },
    stations: [
      { kind: 'warehouse', label: { ja: '週ごとのList倉庫', vi: 'Kho List theo tuần' } },
      { kind: 'scope', label: { ja: '掲載対象と面', vi: 'Phạm vi và mặt đăng' } },
      { kind: 'match', label: { ja: '両面を照合', vi: 'Đối chiếu hai mặt' } },
      { kind: 'ai', label: { ja: 'AI確認', vi: 'AI kiểm chứng' } },
      { kind: 'reportCrop', label: { ja: 'レポート＋切り抜き', vi: 'Báo cáo + ảnh cắt' } },
    ],
    payloads: [['diff', 'flyer', 'flyerB'], ['listO', 'flyer', 'flyerB'], ['need', 'flyer', 'flyerB'], ['rowsQ'], ['rowsOK']],
    steps: [
      {
        role: 'user',
        title: { ja: '修正リストとチラシを添付', vi: 'Đính kèm 修正リスト và tờ rơi' },
        body: {
          ja: '担当者が「修正リスト（PDF）」と「チラシの表・ウラ（PDF）」をMarkerに入れて、「修正リストチェック」を選びます。',
          vi: 'Người phụ trách đưa “修正リスト – danh sách sửa (PDF)” và tờ rơi mặt trước, mặt sau (PDF) vào Marker rồi chọn “Kiểm tờ rơi với 修正リスト”.',
        },
      },
      {
        role: 'prog',
        title: { ja: '週ごとのList倉庫', vi: 'Kho List theo tuần' },
        body: {
          ja: '最初のラフリストが土台です。その後の修正リストは「差分だけ」（○追加・△変更・×削除）なので、順番に重ねて「今の正しいList」を作ります。',
          vi: 'Bản ラフリスト đầu tiên là gốc. Các 修正リスト sau chỉ ghi phần thay đổi (○ thêm, △ sửa, × xoá), nên chương trình áp lần lượt để dựng “List đúng ở thời điểm hiện tại”.',
        },
      },
      {
        role: 'prog',
        title: { ja: '掲載する商品と面を決める', vi: 'Xác định sản phẩm phải đăng và mặt đăng' },
        body: {
          ja: '非掲載の行や削除された行を外し、大型版・小型版、表・ウラのどこに載るべきかを決めます。同じチラシを使うList（A・B）は1つにまとめます。',
          vi: 'Bỏ các dòng không đăng và dòng đã xoá; xác định mỗi sản phẩm phải nằm ở bản lớn hay bản nhỏ, mặt trước hay mặt sau. Các List dùng chung một tờ rơi (A, B) được gộp làm một.',
        },
      },
      {
        role: 'prog',
        title: { ja: '両面を読んで照合', vi: 'Đọc hai mặt và đối chiếu' },
        body: {
          ja: 'チラシの表とウラを読み、商品名と税込価格をListと照らし合わせます。両面を見るので、「抜け」と「反対の面に載っている」を区別できます。',
          vi: 'Đọc cả mặt trước và mặt sau, so tên sản phẩm và giá đã gồm thuế với List. Nhờ xem cả hai mặt nên phân biệt được “thiếu” với “in sang mặt kia”.',
        },
      },
      {
        role: 'ai',
        title: { ja: 'AIが「要確認」を全件チェック', vi: 'AI kiểm mọi dòng “cần xác nhận”' },
        body: {
          ja: '「要確認」の行はすべて、AIが切り抜き画像を見て判断します。正しければ「問題なし」へ、間違いなら該当する項目へ移します。',
          vi: 'Mọi dòng “cần xác nhận” đều được AI xem ảnh cắt rồi kết luận: đúng thì chuyển sang “không có vấn đề”, sai thì chuyển về đúng mục lỗi.',
        },
      },
      {
        role: 'out',
        legend: 'report5',
        title: { ja: 'レポートと切り抜き画像', vi: 'Báo cáo kèm ảnh cắt' },
        body: {
          ja: '5色のレポートに加えて、指摘した場所の切り抜き画像が付きます。どこを直せばよいか、ひと目で分かります。',
          vi: 'Ngoài báo cáo 5 màu còn có ảnh cắt đúng vị trí từng lỗi trên tờ rơi, nhìn là biết cần sửa chỗ nào.',
        },
      },
    ],
  },
  {
    id: 'list',
    color: '#12a073',
    client: 'York',
    name: { ja: '掲載商品リスト', vi: 'Danh sách đăng tờ rơi' },
    sub: { ja: 'Listを版ごと・日ごとに整理', vi: 'Chia List theo bản và theo ngày' },
    stations: [
      { kind: 'readListPlain', label: { ja: 'Listを読む', vi: 'Đọc List' } },
      { kind: 'editions', label: { ja: '版ごとに分ける', vi: 'Chia theo bản' } },
      { kind: 'days', label: { ja: '日ごと・変更点', vi: 'Theo ngày và thay đổi' } },
      { kind: 'excel', label: { ja: '画面とExcel', vi: 'Màn hình và Excel' } },
    ],
    payloads: [['list', 'list2', 'list'], ['need'], ['edA', 'edB', 'edC'], ['xl', 'xl', 'xl']],
    steps: [
      {
        role: 'user',
        title: { ja: '1つの号のListを添付して「実行」', vi: 'Đính kèm List của một kỳ rồi bấm “Chạy”' },
        body: {
          ja: '担当者がその号のList（PDF）をまとめて入れて、実行ボタンを押すだけ。号はファイル名から自動で読み取ります。',
          vi: 'Người phụ trách đưa các file List (PDF) của một kỳ (号) vào và bấm Chạy. Số kỳ được đọc tự động từ tên file.',
        },
      },
      {
        role: 'prog',
        title: { ja: 'Listを読み取る（AIは使いません）', vi: 'Đọc List (không dùng AI)' },
        body: {
          ja: 'プログラムがListを読み、商品をリスト番号で見分けます。同じ番号に新しい版があれば、最新の内容を使います。',
          vi: 'Chương trình đọc List và nhận diện sản phẩm bằng số List (リスト番号). Cùng một số mà có bản mới hơn thì lấy nội dung mới nhất.',
        },
      },
      {
        role: 'prog',
        title: { ja: '版ごとに分ける', vi: 'Chia theo bản (版)' },
        body: {
          ja: '店舗の一覧表をもとに、商品を3つの版（日常版・郊外小型版・毎日来店型版）に振り分けます。',
          vi: 'Dựa vào bảng cửa hàng, chương trình xếp sản phẩm vào 3 bản tờ rơi (日常版・郊外小型版・毎日来店型版).',
        },
      },
      {
        role: 'prog',
        legend: 'list3',
        title: { ja: '掲載日ごとに並べ、変更に色を付ける', vi: 'Xếp theo ngày đăng, tô màu thay đổi' },
        body: {
          ja: '1日目・2日目・通し・削除に分けます。変更した商品は「項目：旧→新」と書き出します。',
          vi: 'Chia thành ngày 1, ngày 2, suốt kỳ (通し) và đã xoá (削除). Sản phẩm có thay đổi được ghi rõ “mục: cũ → mới”.',
        },
      },
      {
        role: 'out',
        title: { ja: '画面で確認、Excelで受け取る', vi: 'Xem trên màn hình, tải Excel' },
        body: {
          ja: '結果は版ごとのタブで画面に表示され、お客様の様式どおりのExcelをダウンロードできます。',
          vi: 'Kết quả hiện trên màn hình theo từng tab của mỗi bản, và tải về được file Excel đúng mẫu của khách hàng.',
        },
      },
    ],
  },
];
