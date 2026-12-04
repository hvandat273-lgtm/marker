// Cầu nối tối thiểu giữa giao diện và ứng dụng desktop. Trình duyệt thường không có `window.flyerDesktop`.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('flyerDesktop', {
  changeProject: () => ipcRenderer.invoke('change-project'),
  openPath: (p) => ipcRenderer.invoke('open-path', p),
});
