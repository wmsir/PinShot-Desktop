<script lang="ts">
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import type { AccountEntitlementsSnapshot } from '../lib/types';

  interface Props {
    open: boolean;
    onClose: () => void;
    onLoginSubmit: (account: string, password: string) => Promise<AccountEntitlementsSnapshot>;
    onRegisterSubmit?: (
      username: string,
      password: string,
      email?: string,
      phone?: string
    ) => Promise<AccountEntitlementsSnapshot>;
  }

  let { open, onClose, onLoginSubmit, onRegisterSubmit }: Props = $props();

  let mode = $state<'login' | 'register'>('login');
  let account = $state('');
  let password = $state('');
  let regUsername = $state('');
  let regPassword = $state('');
  let regConfirm = $state('');
  let regEmail = $state('');
  let regPhone = $state('');
  let showPassword = $state(false);
  let submitting = $state(false);
  let errorMsg = $state('');
  let accountInputEl = $state<HTMLInputElement | null>(null);
  let regUsernameInputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    if (!open) return;
    errorMsg = '';
    showPassword = false;
    void tick().then(() => {
      if (mode === 'login') {
        accountInputEl?.focus();
      } else {
        regUsernameInputEl?.focus();
      }
    });
  });

  function switchMode(next: 'login' | 'register'): void {
    if (submitting || mode === next) return;
    mode = next;
    errorMsg = '';
    void tick().then(() => {
      if (next === 'login') {
        accountInputEl?.focus();
      } else {
        regUsernameInputEl?.focus();
      }
    });
  }

  function formatErr(err: unknown): string {
    const raw = err instanceof Error ? err.message : String(err ?? '');
    return raw.replace(/^Error:\s*/i, '').trim() || '操作失败，请稍后重试';
  }

  async function handleSubmit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (submitting) return;
    errorMsg = '';

    if (mode === 'login') {
      const acct = account.trim();
      if (!acct) {
        errorMsg = '请输入用户名、邮箱或手机号';
        return;
      }
      if (!password) {
        errorMsg = '请输入登录密码';
        return;
      }
      submitting = true;
      try {
        await onLoginSubmit(acct, password);
        password = '';
        onClose();
      } catch (err) {
        errorMsg = formatErr(err);
      } finally {
        submitting = false;
      }
      return;
    }

    if (!onRegisterSubmit) return;
    const uname = regUsername.trim();
    if (uname.length < 2) {
      errorMsg = '用户名至少需要 2 个字符';
      return;
    }
    if (regPassword.length < 6) {
      errorMsg = '登录密码长度至少为 6 位';
      return;
    }
    if (regPassword !== regConfirm) {
      errorMsg = '两次输入的密码不一致，请重新核对';
      return;
    }
    submitting = true;
    try {
      await onRegisterSubmit(uname, regPassword, regEmail.trim() || undefined, regPhone.trim() || undefined);
      regPassword = '';
      regConfirm = '';
      onClose();
    } catch (err) {
      errorMsg = formatErr(err);
    } finally {
      submitting = false;
    }
  }

  function handleBackdropMouseDown(e: MouseEvent): void {
    if (e.target === e.currentTarget && !submitting) {
      onClose();
    }
  }

  function handleWindowKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (open && e.key === 'Escape' && !submitting) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeyDown} />

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="login-backdrop"
    role="dialog"
    aria-modal="true"
    aria-labelledby="fwpt-direct-login-title"
    tabindex="-1"
    onmousedown={handleBackdropMouseDown}
  >
    <div class="login-modal card">
      <div class="lm-head">
        <div class="lm-brand">
          <div class="lm-logo">
            <Icon name="shield-check" size={18} />
          </div>
          <div>
            <h3 id="fwpt-direct-login-title">
              {mode === 'login' ? '应用内直连登录 FWPT 账号' : '注册 FWPT 统一账号'}
            </h3>
            <p class="lm-sub">fwpt.cn · 无需跳转浏览器，登录即自动同步多端专业版授权</p>
          </div>
        </div>
        <button
          type="button"
          class="lm-close"
          disabled={submitting}
          aria-label="关闭登录弹窗"
          onclick={onClose}
        >
          <Icon name="x" size={16} />
        </button>
      </div>

      {#if onRegisterSubmit}
        <div class="lm-tabs" role="tablist" aria-label="登录或注册切换">
          <button
            type="button"
            class="lm-tab"
            class:active={mode === 'login'}
            role="tab"
            aria-selected={mode === 'login'}
            disabled={submitting}
            onclick={() => switchMode('login')}
          >
            账号登录
          </button>
          <button
            type="button"
            class="lm-tab"
            class:active={mode === 'register'}
            role="tab"
            aria-selected={mode === 'register'}
            disabled={submitting}
            onclick={() => switchMode('register')}
          >
            注册新账号
          </button>
        </div>
      {/if}

      <form class="lm-form" onsubmit={handleSubmit}>
        {#if mode === 'login'}
          <label class="lm-field">
            <span>账号</span>
            <input
              bind:this={accountInputEl}
              type="text"
              class="lm-input"
              bind:value={account}
              placeholder="用户名 / 邮箱 / 手机号"
              autocomplete="username"
              disabled={submitting}
              required
            />
          </label>

          <label class="lm-field">
            <span class="lm-label-row">
              <span>密码</span>
              <button
                type="button"
                class="lm-toggle-pwd"
                tabindex="-1"
                onclick={() => (showPassword = !showPassword)}
              >
                {showPassword ? '隐藏密码' : '显示密码'}
              </button>
            </span>
            <input
              type={showPassword ? 'text' : 'password'}
              class="lm-input"
              bind:value={password}
              placeholder="请输入 FWPT 登录密码"
              autocomplete="current-password"
              disabled={submitting}
              required
            />
          </label>
        {:else}
          <label class="lm-field">
            <span>用户名</span>
            <input
              bind:this={regUsernameInputEl}
              type="text"
              class="lm-input"
              bind:value={regUsername}
              placeholder="2–32 位字母、数字或中文"
              autocomplete="username"
              disabled={submitting}
              required
            />
          </label>

          <div class="lm-grid-2">
            <label class="lm-field">
              <span>登录密码</span>
              <input
                type={showPassword ? 'text' : 'password'}
                class="lm-input"
                bind:value={regPassword}
                placeholder="至少 6 位"
                autocomplete="new-password"
                disabled={submitting}
                required
              />
            </label>
            <label class="lm-field">
              <span>确认密码</span>
              <input
                type={showPassword ? 'text' : 'password'}
                class="lm-input"
                bind:value={regConfirm}
                placeholder="再次输入密码"
                autocomplete="new-password"
                disabled={submitting}
                required
              />
            </label>
          </div>

          <label class="lm-show-pwd">
            <input type="checkbox" bind:checked={showPassword} disabled={submitting} />
            <span>显示明文密码</span>
          </label>

          <div class="lm-grid-2">
            <label class="lm-field">
              <span>邮箱（选填）</span>
              <input
                type="email"
                class="lm-input"
                bind:value={regEmail}
                placeholder="用于找回与授权通知"
                autocomplete="email"
                disabled={submitting}
              />
            </label>
            <label class="lm-field">
              <span>手机号（选填）</span>
              <input
                type="tel"
                class="lm-input"
                bind:value={regPhone}
                placeholder="方便后续登录"
                autocomplete="tel"
                disabled={submitting}
              />
            </label>
          </div>
        {/if}

        {#if errorMsg}
          <div class="lm-error" role="alert">
            {errorMsg}
          </div>
        {/if}

        <div class="lm-actions">
          <button
            type="button"
            class="btn btn-secondary"
            disabled={submitting}
            onclick={onClose}
          >
            取消
          </button>
          <button
            type="submit"
            class="btn btn-primary lm-submit"
            disabled={submitting}
          >
            <Icon name={submitting ? 'loader' : 'log-in'} size={14} />
            {#if submitting}
              {mode === 'login' ? '正在登录并同步授权…' : '正在创建并登录…'}
            {:else}
              {mode === 'login' ? '立即登录' : '注册并登录'}
            {/if}
          </button>
        </div>

        <p class="lm-footnote">
          采用 HTTPS 加密通道直连 fwpt.cn 认证中心，本机凭据加密存放于系统凭据管理器，绝不明文落盘。
        </p>
      </form>
    </div>
  </div>
{/if}

<style>
  .login-backdrop {
    position: fixed;
    inset: 0;
    z-index: 95;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }

  .login-modal {
    width: min(440px, 100%);
    padding: 22px 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
    animation: studio-modal-in 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .lm-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .lm-brand {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
  }

  .lm-logo {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--brand-soft);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .lm-head h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .lm-sub {
    margin: 2px 0 0;
    font-size: 11.5px;
    color: var(--text-muted);
    line-height: 1.4;
  }

  .lm-close {
    width: 28px;
    height: 28px;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }

  .lm-close:hover:not(:disabled) {
    background: var(--bg-input);
    color: var(--text-primary);
  }

  .lm-tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
    padding: 3px;
    border-radius: 9px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .lm-tab {
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    padding: 7px 10px;
    border-radius: 7px;
    cursor: pointer;
    transition: background-color 0.14s ease, color 0.14s ease;
  }

  .lm-tab.active {
    background: var(--bg-card);
    color: var(--brand-text);
    box-shadow: var(--shadow-sm);
  }

  .lm-form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .lm-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .lm-label-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .lm-toggle-pwd {
    border: none;
    background: transparent;
    color: var(--brand-text);
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    padding: 0;
  }

  .lm-show-pwd {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-secondary);
    cursor: pointer;
    align-self: flex-start;
  }

  .lm-show-pwd input[type='checkbox'] {
    margin: 0;
    cursor: pointer;
  }

  .lm-input {
    width: 100%;
    box-sizing: border-box;
    padding: 9px 11px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 13px;
    font-family: inherit;
    outline: none;
    transition: border-color 0.14s ease, box-shadow 0.14s ease;
  }

  .lm-input:focus {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 3px var(--brand-ring);
    background: var(--bg-card);
  }

  .lm-grid-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .lm-error {
    padding: 9px 11px;
    border-radius: 8px;
    background: var(--status-danger-bg);
    color: var(--status-danger);
    font-size: 12px;
    line-height: 1.45;
  }

  .lm-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 2px;
  }

  .lm-submit {
    min-width: 124px;
  }

  .lm-footnote {
    margin: 0;
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.45;
    text-align: center;
  }
</style>
