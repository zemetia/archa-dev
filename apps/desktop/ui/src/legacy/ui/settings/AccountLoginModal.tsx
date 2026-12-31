import { useEffect, useRef, useState } from 'react';
import {
  CheckCircle2,
  CircleAlert,
  Copy,
  ExternalLink,
  Loader2,
  LogIn,
  X,
} from 'lucide-react';
import type { AccountAgent, AgentAccount, AgentCli, LoginState } from '@archa/protocol';
import { loadAccounts, toast, useStore } from '../../lib/store';
import { Button, cn, TextInput } from '../controls';
import { BrandTile, type Brand } from './Logo';

type StepKind = 'email' | 'starting' | 'auth' | 'success' | 'error';

interface AccountLoginModalProps {
  agent: AccountAgent;
  cli: AgentCli;
  existingAccount?: AgentAccount;
  onClose: () => void;
}

const BRAND_BY_AGENT: Record<AccountAgent, Brand> = {
  claude: 'claude',
  agy: 'agy',
  codex: 'codex',
};

function isValidEmail(raw: string): boolean {
  const s = raw.trim();
  const at = s.indexOf('@');
  if (at <= 0 || at !== s.lastIndexOf('@')) return false;
  const domain = s.slice(at + 1);
  return domain.includes('.') && !domain.startsWith('.') && !domain.endsWith('.') && !/\s/.test(s);
}

/**
 * Step-by-step in-app OAuth login dialog (Bahasa Indonesia) for Claude Code, Antigravity, and Codex.
 * Runs the CLI hidden in the background, shows the login URL as button + copy, accepts the pasted
 * verification code, and cancels/kills the CLI process tree on cancel or close.
 */
export function AccountLoginModal({ agent, cli, existingAccount, onClose }: AccountLoginModalProps) {
  const [step, setStep] = useState<StepKind>('email');
  const [email, setEmail] = useState(existingAccount?.email || existingAccount?.name || '');
  const [accountId, setAccountId] = useState<string | null>(existingAccount?.id ?? null);
  const [loginState, setLoginState] = useState<LoginState | null>(null);
  const [code, setCode] = useState('');
  const [submittingCode, setSubmittingCode] = useState(false);
  const [copied, setCopied] = useState(false);
  const [diagCopied, setDiagCopied] = useState(false);
  const [errorMsg, setErrorMsg] = useState('');
  const [diagnostic, setDiagnostic] = useState('');
  const [savedEmail, setSavedEmail] = useState('');
  const activeIdRef = useRef<string | null>(existingAccount?.id ?? null);
  const finishedRef = useRef(false);

  const label = cli.label;
  const isRetry = Boolean(existingAccount);
  const emailValid = isValidEmail(email);

  const cancelRunning = async (id?: string | null) => {
    const target = id ?? activeIdRef.current;
    if (!target || finishedRef.current) return;
    const client = useStore.getState().client;
    if (!client) return;
    try {
      await client.call('accounts.login.cancel', { id: target });
    } catch {
      /* best-effort cleanup */
    }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void cancelRunning();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleClose = () => {
    void cancelRunning();
    onClose();
  };

  const startFlow = async () => {
    const client = useStore.getState().client;
    if (!client) {
      setErrorMsg('Koneksi ke aplikasi belum siap. Coba lagi.');
      setStep('error');
      return;
    }
    const cleanEmail = email.trim();
    if (!isValidEmail(cleanEmail)) return;
    if (!cli.bin) {
      setErrorMsg(`CLI ${label} tidak ditemukan di PATH. Pasang CLI terlebih dahulu lalu coba lagi.`);
      setStep('error');
      return;
    }

    setErrorMsg('');
    setDiagnostic('');
    setDiagCopied(false);
    setCode('');
    setCopied(false);
    setStep('starting');

    try {
      let targetId = accountId;
      if (!targetId) {
        const created = await client.call('accounts.create', {
          agent,
          email: cleanEmail,
          name: cleanEmail,
        });
        targetId = created.id;
        setAccountId(created.id);
        activeIdRef.current = created.id;
      }

      const st = await client.call('accounts.login.start', {
        id: targetId,
        email: cleanEmail,
      });
      setLoginState(st);
      if (st.error) {
        setErrorMsg(st.error);
        setDiagnostic(st.diagnostic ?? '');
        setStep('error');
        return;
      }
      if (!st.url && !st.active) {
        setErrorMsg('Link login tidak muncul. Pastikan CLI terpasang dengan benar lalu coba lagi.');
        setStep('error');
        return;
      }
      setStep('auth');
    } catch (e) {
      setErrorMsg((e as Error).message || 'Gagal memulai proses login.');
      setStep('error');
    }
  };

  const openLoginLink = async () => {
    const url = loginState?.url;
    if (!url) return;
    const client = useStore.getState().client;
    try {
      if (client) {
        await client.call('shell.openExternal', { url });
        return;
      }
    } catch {
      /* fallback below */
    }
    window.open(url, '_blank', 'noopener,noreferrer');
  };

  const copyLoginLink = async () => {
    const url = loginState?.url;
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
      setCopied(true);
      toast('Link login disalin');
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      toast('Gagal menyalin link. Silakan salin manual.', 'error');
    }
  };

  const submitVerificationCode = async () => {
    const cleanCode = code.trim();
    if (!cleanCode || !accountId) return;
    const client = useStore.getState().client;
    if (!client) return;

    setSubmittingCode(true);
    setErrorMsg('');
    try {
      const updated = await client.call('accounts.login.code', {
        id: accountId,
        code: cleanCode,
      });
      finishedRef.current = true;
      setSavedEmail(updated.email || updated.name || email.trim());
      setCode('');
      setStep('success');
      await loadAccounts();
      toast(`Akun ${updated.email || updated.name} berhasil disimpan`);
    } catch (e) {
      const raw = (e as Error).message || 'Kode verifikasi tidak valid atau login gagal.';
      const marker = '--- LAPORAN DIAGNOSA ---';
      const idx = raw.indexOf(marker);
      if (idx >= 0) {
        setErrorMsg(raw.slice(0, idx).trim());
        setDiagnostic(raw.slice(idx + marker.length).trim());
      } else {
        setErrorMsg(raw);
        setDiagnostic(loginState?.diagnostic ?? '');
      }
      setStep('error');
    } finally {
      setSubmittingCode(false);
    }
  };

  const isolationNote =
    agent === 'claude'
      ? 'Akun ini disimpan di folder konfigurasi terpisah (CLAUDE_CONFIG_DIR) sehingga tidak menimpa login komputer Anda.'
      : agent === 'agy'
        ? 'Akun ini disimpan terpisah di ArchaDev. Login komputer Anda saat ini akan dipulihkan otomatis setelah proses selesai.'
        : 'Akun ini disimpan di folder CODEX_HOME terpisah sehingga tidak menimpa login komputer Anda.';

  const stepIndex =
    step === 'email' ? 1 : step === 'starting' || step === 'auth' ? 2 : 4;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-[2px]"
      role="dialog"
      aria-modal="true"
      aria-label={isRetry ? `Login ulang ${label}` : `Tambah akun ${label}`}
    >
      <div className="w-full max-w-[460px] overflow-hidden rounded-2xl border border-line bg-panel shadow-2xl">
        {/* Header */}
        <div className="flex items-center gap-3 border-b border-line px-5 py-4">
          <BrandTile brand={BRAND_BY_AGENT[agent]} size="md" />
          <div className="min-w-0 flex-1">
            <h3 className="text-[14.5px] font-semibold tracking-tight text-fg">
              {isRetry ? `Login ulang ${label}` : `Tambah akun ${label}`}
            </h3>
            <p className="text-[11.5px] text-fg-subtle">
              Langkah {stepIndex} dari 4 · Login terisolasi di dalam aplikasi
            </p>
          </div>
          <button
            type="button"
            onClick={handleClose}
            aria-label="Tutup dialog"
            className="flex h-7 w-7 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-3 hover:text-fg"
          >
            <X size={15} />
          </button>
        </div>

        {/* Body */}
        <div className="space-y-4 px-5 py-4">
          {/* Stepper indicator */}
          <div className="flex items-center gap-1.5 text-[11px]">
            {[
              { n: 1, t: 'Email' },
              { n: 2, t: 'Link login' },
              { n: 3, t: 'Tempel kode' },
              { n: 4, t: 'Selesai' },
            ].map((s) => {
              const active =
                (step === 'email' && s.n === 1) ||
                ((step === 'starting' || step === 'auth') && (s.n === 2 || (s.n === 3 && Boolean(loginState?.url)))) ||
                ((step === 'success' || step === 'error') && s.n === 4);
              const done =
                (s.n === 1 && step !== 'email') ||
                (s.n === 2 && (step === 'auth' || step === 'success')) ||
                (s.n === 3 && step === 'success');
              return (
                <div
                  key={s.n}
                  className={cn(
                    'flex flex-1 items-center gap-1 rounded-full border px-2 py-1',
                    done
                      ? 'border-ok/40 bg-ok/10 text-ok'
                      : active
                        ? 'border-accent/50 bg-accent/10 text-fg'
                        : 'border-line bg-panel-2/40 text-fg-subtle',
                  )}
                >
                  <span className="font-mono text-[10px] font-semibold">{s.n}</span>
                  <span className="truncate">{s.t}</span>
                </div>
              );
            })}
          </div>

          {step === 'email' && (
            <div className="space-y-3">
              <div>
                <label htmlFor="login-email" className="mb-1.5 block text-[12px] font-medium text-fg">
                  1. Masukkan email akun {label}
                </label>
                <TextInput
                  value={email}
                  onChange={setEmail}
                  placeholder="nama@email.com"
                  autoFocus
                  ariaLabel="Email akun"
                  onEnter={() => {
                    if (emailValid && cli.bin) void startFlow();
                  }}
                />
                {email.trim().length > 0 && !emailValid && (
                  <p className="mt-1 text-[11px] text-warn">
                    Masukkan alamat email yang valid (contoh: nama@email.com).
                  </p>
                )}
              </div>
              {!cli.bin && (
                <div className="flex items-start gap-2 rounded-lg border border-warn/30 bg-warn/10 p-2.5 text-[11.5px] text-warn">
                  <CircleAlert size={14} className="mt-0.5 shrink-0" />
                  <span>CLI {label} tidak ditemukan di PATH. Pasang CLI terlebih dahulu untuk login.</span>
                </div>
              )}
              <p className="text-[11.5px] leading-relaxed text-fg-subtle">{isolationNote}</p>
              <div className="flex justify-end gap-2 pt-1">
                <Button variant="ghost" onClick={handleClose}>
                  Batal
                </Button>
                <Button variant="primary" disabled={!emailValid || !cli.bin} onClick={() => void startFlow()}>
                  <LogIn size={13} />
                  Mulai login
                </Button>
              </div>
            </div>
          )}

          {step === 'starting' && (
            <div className="space-y-4 py-2">
              <div className="flex items-center gap-2.5 text-[12.5px] text-fg-muted">
                <Loader2 size={16} className="animate-spin text-accent" />
                <span>Menjalankan {label} di latar belakang dan menyiapkan link login…</span>
              </div>
              <p className="text-[11.5px] text-fg-subtle">
                Email: <span className="font-medium text-fg-muted">{email.trim()}</span>
              </p>
              <div className="flex justify-end">
                <Button variant="ghost" onClick={handleClose}>
                  Batal
                </Button>
              </div>
            </div>
          )}

          {step === 'auth' && (
            <div className="space-y-3.5">
              {/* Step 2: Open / copy login URL */}
              <div className="space-y-2 rounded-xl border border-line bg-panel-2/60 p-3">
                <div className="text-[12px] font-medium text-fg">
                  2. Buka link login di browser Anda
                </div>
                <p className="text-[11.5px] leading-relaxed text-fg-subtle">
                  {agent === 'agy'
                    ? `Masuk ke Google menggunakan akun ${email.trim()}, lalu salin kode otorisasi (atau seluruh URL callback) yang tampil.`
                    : `Masuk ke akun ${email.trim()} di browser, lalu salin kode verifikasi yang ditampilkan.`}
                </p>
                {loginState?.url ? (
                  <>
                    <div className="flex flex-wrap gap-2">
                      <Button variant="primary" onClick={() => void openLoginLink()}>
                        <ExternalLink size={13} />
                        Buka link login
                      </Button>
                      <Button variant="secondary" onClick={() => void copyLoginLink()}>
                        <Copy size={13} />
                        {copied ? 'Tersalin!' : 'Salin link'}
                      </Button>
                    </div>
                    <div className="truncate rounded-md bg-app/70 px-2 py-1 font-mono text-[10.5px] text-fg-subtle" title={loginState.url}>
                      {loginState.url}
                    </div>
                  </>
                ) : (
                  <div className="flex items-center gap-2 text-[11.5px] text-fg-muted">
                    <Loader2 size={13} className="animate-spin" />
                    Menunggu link login dari CLI…
                  </div>
                )}
              </div>

              {/* Step 3: Paste code */}
              <div className="space-y-2 rounded-xl border border-line bg-panel-2/60 p-3">
                <div className="text-[12px] font-medium text-fg">
                  3. Tempel kode verifikasi di sini
                </div>
                <TextInput
                  value={code}
                  onChange={setCode}
                  mono
                  placeholder={agent === 'agy' ? 'Tempel kode otorisasi atau URL callback…' : 'Tempel kode verifikasi…'}
                  ariaLabel="Kode verifikasi"
                  onEnter={() => {
                    if (code.trim() && !submittingCode) void submitVerificationCode();
                  }}
                />
                {!code.trim() && (
                  <p className="text-[11px] text-fg-subtle">
                    Tempel kode dari halaman browser untuk mengaktifkan tombol verifikasi.
                  </p>
                )}
              </div>

              <div className="flex items-center justify-between gap-2 pt-1">
                <Button variant="ghost" onClick={handleClose}>
                  Batal
                </Button>
                <Button
                  variant="primary"
                  disabled={!code.trim() || submittingCode}
                  onClick={() => void submitVerificationCode()}
                >
                  {submittingCode ? <Loader2 size={13} className="animate-spin" /> : <LogIn size={13} />}
                  {submittingCode ? 'Memverifikasi…' : 'Verifikasi & Simpan'}
                </Button>
              </div>
            </div>
          )}

          {step === 'success' && (
            <div className="space-y-3 py-2">
              <div className="flex items-start gap-2.5 rounded-xl border border-ok/30 bg-ok/10 p-3 text-ok">
                <CheckCircle2 size={18} className="mt-0.5 shrink-0" />
                <div className="space-y-1">
                  <div className="text-[13px] font-semibold">Login berhasil!</div>
                  <p className="text-[11.5px] leading-relaxed text-fg-muted">
                    Akun <span className="font-medium text-fg">{savedEmail}</span> sudah tersimpan dan siap digunakan dengan satu klik. Login komputer Anda tetap aman dan tidak tertimpa.
                  </p>
                </div>
              </div>
              <div className="flex justify-end">
                <Button variant="primary" onClick={onClose}>
                  Selesai
                </Button>
              </div>
            </div>
          )}

          {step === 'error' && (
            <div className="space-y-3 py-2">
              <div className="flex items-start gap-2.5 rounded-xl border border-danger/30 bg-danger/10 p-3 text-danger">
                <CircleAlert size={18} className="mt-0.5 shrink-0" />
                <div className="space-y-1">
                  <div className="text-[13px] font-semibold">Login belum berhasil</div>
                  <p className="whitespace-pre-wrap text-[11.5px] leading-relaxed text-fg-muted">
                    {errorMsg || 'Terjadi kesalahan saat memproses login. Silakan coba lagi.'}
                  </p>
                </div>
              </div>
              {diagnostic && (
                <div className="space-y-2 rounded-xl border border-line bg-panel-2/60 p-3">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11.5px] font-medium text-fg-muted">
                      Laporan diagnosa (tanpa rahasia/token)
                    </span>
                    <Button
                      variant="secondary"
                      onClick={() => {
                        void navigator.clipboard
                          .writeText(diagnostic)
                          .then(() => {
                            setDiagCopied(true);
                            toast('Laporan diagnosa disalin');
                            window.setTimeout(() => setDiagCopied(false), 2000);
                          })
                          .catch(() => toast('Gagal menyalin laporan.', 'error'));
                      }}
                    >
                      <Copy size={12} />
                      {diagCopied ? 'Tersalin!' : 'Salin laporan diagnosa'}
                    </Button>
                  </div>
                  <pre className="max-h-36 overflow-auto whitespace-pre-wrap rounded-lg bg-app/70 p-2 font-mono text-[10.5px] text-fg-subtle">
                    {diagnostic}
                  </pre>
                </div>
              )}
              <div className="flex justify-end gap-2">
                <Button variant="ghost" onClick={handleClose}>
                  Tutup
                </Button>
                <Button variant="primary" onClick={() => void startFlow()}>
                  Coba lagi
                </Button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
