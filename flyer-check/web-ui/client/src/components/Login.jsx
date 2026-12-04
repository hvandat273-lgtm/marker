import { useState } from 'react';
import { authApi } from '../api.js';
import { useT } from '../i18n.js';
import { LangToggle } from './Composer.jsx';
import { Icon } from './icons.jsx';

export function LoginPage({ lang, onLang, onLoggedIn }) {
  const t = useT();
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const submit = async (e) => {
    e.preventDefault();
    setBusy(true);
    setError('');
    try {
      const { user } = await authApi.login(username.trim(), password);
      onLoggedIn(user);
    } catch (err) {
      setError(err.message);
      setPassword('');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="auth-page">
      <div className="auth-lang"><LangToggle lang={lang} onLang={onLang} /></div>
      <form className="auth-card" onSubmit={submit}>
        <h1 className="auth-title">
          <span className="welcome-mark"><Icon name="check" /></span>
          {t('loginTitle')}
        </h1>
        <label className="field">
          <span>{t('username')}</span>
          <input autoFocus autoComplete="username" value={username} onChange={(e) => setUsername(e.target.value)} />
        </label>
        <label className="field">
          <span>{t('password')}</span>
          <input type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
        </label>
        {error && <p className="form-error" role="alert">{error}</p>}
        <button className="btn primary" disabled={busy || !username.trim() || !password}>{busy ? t('loggingIn') : t('login')}</button>
      </form>
    </div>
  );
}

// Đổi mật khẩu: forced = lần đăng nhập đầu / vừa được cấp lại (toàn trang, không huỷ được).
export function PasswordForm({ forced = false, onDone, onCancel }) {
  const t = useT();
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [again, setAgain] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const submit = async (e) => {
    e.preventDefault();
    if (next !== again) return setError(t('passwordMismatch'));
    setBusy(true);
    setError('');
    try {
      const { user } = await authApi.changePassword(current, next);
      onDone(user);
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <form className="auth-card" onSubmit={submit}>
      <h1 className="auth-title">{forced ? t('mustChangeTitle') : t('changePassword')}</h1>
      {forced && <p className="auth-hint">{t('mustChangeHint')}</p>}
      <label className="field">
        <span>{t('currentPassword')}</span>
        <input type="password" autoFocus autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.target.value)} />
      </label>
      <label className="field">
        <span>{t('newPassword')}</span>
        <input type="password" autoComplete="new-password" value={next} onChange={(e) => setNext(e.target.value)} />
      </label>
      <label className="field">
        <span>{t('confirmPassword')}</span>
        <input type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} />
      </label>
      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="form-actions">
        {onCancel && <button type="button" className="btn ghost" onClick={onCancel}>{t('cancel')}</button>}
        <button className="btn primary" disabled={busy || !current || next.length < 8 || !again}>{t('save')}</button>
      </div>
    </form>
  );
}
