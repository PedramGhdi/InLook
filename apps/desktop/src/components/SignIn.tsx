import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useRef, useState } from "react";
import { commands, type ProviderView_Serialize as Provider, type SignInResult } from "../bindings";
import { errorMessage } from "../lib/api";

type Step =
  | { kind: "choose" }
  | { kind: "form"; provider: Provider | "other" }
  | { kind: "busy"; provider: Provider | "other" };

interface Props {
  open: boolean;
  /** True when no account exists yet, which changes the wording. */
  firstRun: boolean;
  onClose: () => void;
  onAdded: (result: SignInResult) => void;
}

export function SignIn({ open, firstRun, onClose, onAdded }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [providers, setProviders] = useState<Provider[]>([]);
  const [step, setStep] = useState<Step>({ kind: "choose" });
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [host, setHost] = useState("");
  const [port, setPort] = useState("993");
  const [plainLocal, setPlainLocal] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    commands.listProviders().then(setProviders, (err: unknown) => setError(errorMessage(err)));
  }, []);

  useEffect(() => {
    const el = dialog.current;
    if (el === null) return;
    if (open && !el.open) {
      setStep({ kind: "choose" });
      setError(null);
      el.showModal();
      // Start on the window itself, like a native sheet, not on the first choice.
      el.focus();
    } else if (!open && el.open) {
      el.close();
    }
  }, [open]);

  const choose = (provider: Provider | "other") => {
    setError(null);
    setPassword("");
    setStep({ kind: "form", provider });
  };

  const submit = async (e: React.SyntheticEvent<HTMLFormElement, SubmitEvent>) => {
    e.preventDefault();
    if (step.kind !== "form") return;
    const provider = step.provider;
    setError(null);
    setStep({ kind: "busy", provider });
    try {
      const server =
        provider === "other" ? { host, port: Number(port) || 993, plain_local: plainLocal } : null;
      const result = await commands.addAccount(provider === "other" ? "other" : provider.id, email, password, server);
      setPassword("");
      onAdded(result);
    } catch (err) {
      setError(errorMessage(err));
      setStep({ kind: "form", provider });
    }
  };

  const goBack = () => {
    setError(null);
    setStep({ kind: "choose" });
  };

  const busy = step.kind === "busy";
  const current = step.kind === "choose" ? null : step.provider;
  const name = current === "other" ? "your mail server" : (current?.name ?? "");

  return (
    <dialog
      ref={dialog}
      tabIndex={-1}
      className="signin"
      aria-labelledby="signin-title"
      onCancel={(e) => {
        if (busy) e.preventDefault();
      }}
      onClose={onClose}
    >
      {step.kind === "choose" ? (
        <div className="signin__body">
          <h2 id="signin-title">{firstRun ? "Add your mail" : "Add another account"}</h2>
          <p className="signin__lead">
            InLook signs in to your provider directly and keeps your mail on this computer.
          </p>
          <ul className="providers" aria-label="Mail providers">
            {providers.map((p) => (
              <li key={p.id}>
                <button
                  type="button"
                  className="provider"
                  disabled={p.unavailable !== null}
                  aria-describedby={p.unavailable ? `why-${p.id}` : undefined}
                  onClick={() => choose(p)}
                >
                  <span className="provider__name">{p.name}</span>
                  <span className="provider__domains">{p.domains}</span>
                </button>
                {p.unavailable ? (
                  <p className="provider__why" id={`why-${p.id}`}>
                    {p.unavailable}
                  </p>
                ) : null}
              </li>
            ))}
            <li>
              <button type="button" className="provider" onClick={() => choose("other")}>
                <span className="provider__name">Other mail server</span>
                <span className="provider__domains">Any IMAP account</span>
              </button>
            </li>
          </ul>
          {error ? (
            <p className="signin__error" role="alert">
              {error}
            </p>
          ) : null}
          <div className="signin__actions">
            <button type="button" className="btn" onClick={onClose}>
              {firstRun ? "Not now" : "Cancel"}
            </button>
          </div>
        </div>
      ) : (
        <form className="signin__body" onSubmit={submit} aria-busy={busy}>
          <h2 id="signin-title">Sign in to {name}</h2>
          <label className="field">
            <span>Email address</span>
            <input
              type="email"
              autoComplete="email"
              autoFocus
              required
              disabled={busy}
              value={email}
              onChange={(e) => setEmail(e.target.value)}
            />
          </label>
          <label className="field">
            <span>App password</span>
            <input
              type="password"
              autoComplete="off"
              required
              disabled={busy}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
          <p className="signin__hint">
            Use an app password, not the one you sign in with on the web. It’s kept in your system keychain.
            {current !== "other" && current?.app_password_url ? (
              <>
                {" "}
                <button
                  type="button"
                  className="linkish"
                  onClick={() => {
                    if (current.app_password_url) void openUrl(current.app_password_url);
                  }}
                >
                  Create one at {current.name}
                </button>
              </>
            ) : null}
          </p>
          {current === "other" ? (
            <div className="field-row">
              <label className="field">
                <span>IMAP server</span>
                <input
                  required
                  disabled={busy}
                  placeholder="imap.example.com"
                  value={host}
                  onChange={(e) => setHost(e.target.value)}
                  spellCheck={false}
                />
              </label>
              <label className="field field--port">
                <span>Port</span>
                <input
                  inputMode="numeric"
                  required
                  disabled={busy}
                  value={port}
                  onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))}
                />
              </label>
              <label className="check">
                <input type="checkbox" disabled={busy} checked={plainLocal} onChange={(e) => setPlainLocal(e.target.checked)} />
                <span>Unencrypted, for a server on this computer</span>
              </label>
            </div>
          ) : null}
          {error ? (
            <p className="signin__error" role="alert">
              {error}
            </p>
          ) : null}
          <div className="signin__actions">
            <button type="button" className="btn" disabled={busy} onClick={goBack}>
              Back
            </button>
            <button type="submit" className="btn btn--primary" disabled={busy}>
              {busy ? "Signing in and fetching mail…" : "Sign in"}
            </button>
          </div>
        </form>
      )}
    </dialog>
  );
}
