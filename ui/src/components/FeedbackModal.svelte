<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import { modalFocus } from '../lib/uiUtils';
  import {
    deleteFwptAccountDirect,
    listFwptFeedbacks,
    markFwptFeedbackRead,
    submitFwptFeedback,
  } from '../lib/api';
  import {
    APP_VERSION,
    type FwptAccountProfile,
    type FwptFeedbackTicket,
  } from '../lib/types';

  interface Props {
    accountProfile: FwptAccountProfile;
    platformName: string;
    onClose: () => void;
    onOpenLogin: () => void;
    onCopyDiagnostics?: () => Promise<void> | void;
    onAccountDeleted: () => Promise<void> | void;
    onUnreadChange: (count: number) => void;
    onNotify: (msg: string) => void;
  }

  let {
    accountProfile,
    platformName,
    onClose,
    onOpenLogin,
    onCopyDiagnostics,
    onAccountDeleted,
    onUnreadChange,
    onNotify,
  }: Props = $props();

  let activeView = $state<'submit' | 'mine' | 'account'>('submit');
  let category = $state<'bug' | 'feature' | 'ux' | 'license' | 'other'>('feature');
  let rating = $state(5);
  let title = $state('');
  let content = $state('');
  let contact = $state('');
  let includeDiag = $state(true);
  let submitting = $state(false);
  let guestSubmitSuccess = $state('');

  let tickets = $state<FwptFeedbackTicket[]>([]);
  let unreadCount = $state(0);
  let loadingTickets = $state(false);
  let markingRead = $state(false);

  let deletePassword = $state('');
  let deletingAccount = $state(false);
  let confirmDeleteArmed = $state(false);
  let disposed = false;
  let ticketFetchSeq = 0;

  const STATUS_TEXT: Record<string, string> = {
    open: '待受理',
    in_progress: '处理中',
    replied: '官方已回复',
    resolved: '已解决',
    closed: '已关闭',
  };

  async function refreshTickets(): Promise<void> {
    if (!accountProfile.loggedIn) {
      tickets = [];
      unreadCount = 0;
      onUnreadChange(0);
      return;
    }
    const reqSeq = ++ticketFetchSeq;
    loadingTickets = true;
    try {
      const res = await listFwptFeedbacks();
      if (disposed || reqSeq !== ticketFetchSeq) return;
      tickets = res.items || [];
      unreadCount = res.unread_count || 0;
      onUnreadChange(unreadCount);
    } catch {
      // Non-fatal on offline transient error
    } finally {
      if (!disposed && reqSeq === ticketFetchSeq) {
        loadingTickets = false;
      }
    }
  }

  onMount(() => {
    disposed = false;
    if (!contact && accountProfile.email) {
      contact = accountProfile.email;
    }
    if (accountProfile.loggedIn) {
      void refreshTickets();
    }
    return () => {
      disposed = true;
    };
  });

  async function handleSubmit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (submitting) return;
    if (content.trim().length < 4) {
      onNotify('反馈内容请至少填写 4 个字');
      return;
    }
    submitting = true;
    try {
      const res = await submitFwptFeedback({
        category,
        rating,
        title: title.trim(),
        content: content.trim(),
        contact: contact.trim(),
        includeDiagnostics: includeDiag,
        diagnosticsSummary: includeDiag
          ? {
              app: 'PinShot Desktop',
              version: APP_VERSION,
              platform: platformName,
            }
          : undefined,
      });
      if (disposed) return;
      const no = res?.data?.ticket_no || '';
      const isGuest = Boolean(res?.data?.guest) || !accountProfile.loggedIn;
      const doneMsg = no
        ? `反馈已提交（编号 ${no}），感谢您的宝贵建议！`
        : '反馈已提交，感谢您的宝贵建议！';
      onNotify(doneMsg);
      title = '';
      content = '';
      if (isGuest) {
        guestSubmitSuccess = doneMsg;
      } else {
        guestSubmitSuccess = '';
        activeView = 'mine';
        await refreshTickets();
      }
    } catch (err) {
      if (!disposed) {
        onNotify(`提交失败：${err instanceof Error ? err.message : String(err)}`);
      }
    } finally {
      if (!disposed) submitting = false;
    }
  }

  async function handleMarkAllRead(): Promise<void> {
    if (markingRead) return;
    markingRead = true;
    try {
      await markFwptFeedbackRead(null, true);
      if (disposed) return;
      tickets = tickets.map((item) => ({ ...item, user_read: true }));
      unreadCount = 0;
      onUnreadChange(0);
      onNotify('已将全部官方回复标记为已读');
    } catch (err) {
      if (!disposed) onNotify(String(err));
    } finally {
      if (!disposed) markingRead = false;
    }
  }

  async function handleDeleteAccount(): Promise<void> {
    if (deletingAccount) return;
    if (!deletePassword) {
      onNotify('请输入当前账号密码以确认注销');
      return;
    }
    if (!confirmDeleteArmed) {
      confirmDeleteArmed = true;
      return;
    }
    deletingAccount = true;
    try {
      const msg = await deleteFwptAccountDirect(deletePassword);
      deletePassword = '';
      confirmDeleteArmed = false;
      onNotify(msg || '账号已永久注销');
      await onAccountDeleted();
      if (!disposed) onClose();
    } catch (err) {
      if (!disposed) {
        confirmDeleteArmed = false;
        onNotify(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if (!disposed) deletingAccount = false;
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && !submitting && !deletingAccount) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div
  class="fb-backdrop"
  role="presentation"
  onmousedown={(e) => {
    if (e.target === e.currentTarget && !submitting && !deletingAccount) onClose();
  }}
>
  <div class="studio-modal-card fb-dialog" role="dialog" aria-modal="true" aria-label="意见反馈与官方回复" use:modalFocus>
    <div class="fb-head">
      <div class="fb-title">
        <Icon name="edit" size={16} />
        <strong>意见反馈与官方回复</strong>
      </div>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        disabled={submitting || deletingAccount}
        aria-label="关闭意见反馈窗口"
        onclick={onClose}
      >
        <Icon name="x" size={14} />
      </button>
    </div>

    <div class="fb-body">
      {#if !accountProfile.loggedIn}
        <div class="fb-gate fb-guest-banner">
          <p>
            当前可直接<strong>免登录提交意见反馈</strong>；登录 <strong>FWPT 账号</strong>后可在「我的反馈」查看工单进度与官方回复。您的截图与贴图始终保存在本机，绝不随反馈自动上传。
          </p>
          <div class="fb-tabs">
            <button
              type="button"
              class="btn btn-sm btn-primary"
              aria-label="登录 FWPT 账号以跟踪工单进度与官方回复"
              onclick={() => {
                onClose();
                onOpenLogin();
              }}
            >
              登录 FWPT 账号
            </button>
            {#if onCopyDiagnostics}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="一键复制脱敏诊断摘要"
                onclick={() => void onCopyDiagnostics()}
              >
                复制脱敏诊断
              </button>
            {/if}
          </div>
        </div>
        {#if guestSubmitSuccess}
          <div class="fb-reply" role="status">
            <div class="fb-reply-head">
              <span>✓ 已收到您的意见反馈</span>
            </div>
            <p class="fb-ticket-text">{guestSubmitSuccess}</p>
          </div>
        {/if}
      {:else}
        <div class="fb-user-strip">
          <span class="fb-user-name">当前账号：{accountProfile.name || accountProfile.sub}</span>
          <div class="fb-tabs">
            <button
              type="button"
              class="btn btn-sm {activeView === 'submit' ? 'btn-primary' : 'btn-secondary'}"
              disabled={submitting || deletingAccount}
              aria-label="切换到提交反馈表单"
              onclick={() => {
                confirmDeleteArmed = false;
                activeView = 'submit';
              }}
            >
              提交反馈
            </button>
            <button
              type="button"
              class="btn btn-sm {activeView === 'mine' ? 'btn-primary' : 'btn-secondary'}"
              disabled={submitting || deletingAccount}
              aria-label="切换到我的反馈与官方回复列表"
              onclick={() => {
                confirmDeleteArmed = false;
                activeView = 'mine';
                void refreshTickets();
              }}
            >
              我的反馈{#if unreadCount > 0} ({unreadCount}){/if}
            </button>
            <button
              type="button"
              class="btn btn-sm {activeView === 'account' ? 'btn-primary' : 'btn-secondary'}"
              disabled={submitting || deletingAccount}
              aria-label="切换到账号安全与自助注销"
              onclick={() => {
                confirmDeleteArmed = false;
                activeView = 'account';
              }}
            >
              账号注销
            </button>
          </div>
        </div>
      {/if}

      {#if !accountProfile.loggedIn || activeView === 'submit'}
          <form class="fb-form" onsubmit={handleSubmit}>
            <div class="fb-row">
              <select
                class="fb-input fb-select"
                aria-label="选择意见反馈分类"
                bind:value={category}
              >
                <option value="feature">功能建议</option>
                <option value="bug">故障 / Bug</option>
                <option value="ux">交互体验</option>
                <option value="license">会员与授权</option>
                <option value="other">其他</option>
              </select>

              <div class="fb-stars" role="group" aria-label="满意度星级评分">
                {#each [1, 2, 3, 4, 5] as n}
                  <button
                    type="button"
                    class="fb-star"
                    class:on={n <= rating}
                    aria-pressed={n <= rating}
                    aria-label={`评分 ${n} 星`}
                    onclick={() => (rating = n)}
                  >
                    ★
                  </button>
                {/each}
              </div>
            </div>

            <input
              type="text"
              class="fb-input"
              maxlength="120"
              placeholder="简短标题（选填，例如：滚动截图拼接优化建议）"
              aria-label="意见反馈标题"
              bind:value={title}
            />

            <textarea
              class="fb-input fb-textarea"
              rows="4"
              maxlength="2000"
              required
              placeholder="请详细描述您遇到的问题、复现步骤或功能建议（至少 4 个字）…"
              aria-label="意见反馈详细内容"
              bind:value={content}
            ></textarea>

            <input
              type="text"
              class="fb-input"
              maxlength="120"
              placeholder="联系方式（邮箱或微信号，选填）"
              aria-label="反馈联系方式"
              bind:value={contact}
            />

            <label class="fb-check">
              <input
                type="checkbox"
                aria-label="附带脱敏运行摘要"
                bind:checked={includeDiag}
              />
              <span>附带脱敏运行摘要（版本号与系统环境，不含任何截图或隐私内容）</span>
            </label>

            <div class="fb-actions">
              <button
                type="submit"
                class="btn btn-primary"
                disabled={submitting}
                aria-label="提交意见反馈到官方工单系统"
              >
                {submitting ? '提交中…' : '提交意见反馈'}
              </button>
            </div>
          </form>
        {:else if accountProfile.loggedIn && activeView === 'mine'}
          <div class="fb-list-bar">
            <span class="muted">共 {tickets.length} 条记录</span>
            <div class="fb-tabs">
              {#if unreadCount > 0}
                <button
                  type="button"
                  class="btn btn-sm btn-soft"
                  disabled={markingRead}
                  aria-label="将全部官方回复标记为已读"
                  onclick={handleMarkAllRead}
                >
                  {markingRead ? '处理中…' : '全部已读'}
                </button>
              {/if}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={loadingTickets}
                aria-label="刷新我的反馈与官方回复列表"
                onclick={() => void refreshTickets()}
              >
                {loadingTickets ? '刷新中…' : '刷新'}
              </button>
            </div>
          </div>

          {#if tickets.length === 0}
            <p class="fb-empty">暂无历史反馈记录，欢迎向我们提交产品建议。</p>
          {:else if accountProfile.loggedIn}
            <div class="fb-tickets">
              {#each tickets as item (item.id)}
                <div class="fb-ticket">
                  <div class="fb-row">
                    <span class="mono muted">{item.ticket_no} · {item.created_at}</span>
                    <span class="fb-badge">{STATUS_TEXT[item.status] || item.status}</span>
                  </div>
                  {#if item.title}
                    <div class="fb-ticket-title">{item.title}</div>
                  {/if}
                  <p class="fb-ticket-text">{item.content}</p>
                  {#if item.admin_reply}
                    <div class="fb-reply">
                      <div class="fb-reply-head">
                        <span>官方回复{!item.user_read ? ' · NEW' : ''}</span>
                        <span class="mono muted">{item.replied_at}</span>
                      </div>
                      <p class="fb-ticket-text">{item.admin_reply}</p>
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        {:else if accountProfile.loggedIn}
          <div class="fb-danger-box">
            <strong>永久注销 FWPT 账号（自助注销通道）</strong>
            <p>
              提交后将立即注销您的 FWPT 账号、失效全部设备登录会话并匿名化云端标识（不可撤销）。本地截图历史与软件配置仍保留在您的设备中。
            </p>
            <div class="fb-row">
              <input
                type="password"
                class="fb-input"
                placeholder="请输入当前账号密码以确认注销"
                aria-label="输入当前账号密码确认永久注销"
                disabled={deletingAccount}
                bind:value={deletePassword}
                oninput={() => {
                  confirmDeleteArmed = false;
                }}
              />
              {#if confirmDeleteArmed}
                <button
                  type="button"
                  class="btn btn-secondary"
                  disabled={deletingAccount}
                  aria-label="取消注销账号"
                  onclick={() => (confirmDeleteArmed = false)}
                >
                  取消
                </button>
              {/if}
              <button
                type="button"
                class="btn btn-danger"
                disabled={deletingAccount}
                aria-label="确认永久注销当前 FWPT 账号"
                onclick={handleDeleteAccount}
              >
                {#if deletingAccount}
                  注销中…
                {:else if confirmDeleteArmed}
                  再次点击确认永久注销
                {:else if accountProfile.loggedIn}
                  确认永久注销
                {/if}
              </button>
            </div>
            {#if confirmDeleteArmed}
              <p class="fb-danger-confirm" role="alert">
                二次确认：此操作将永久注销当前账号且无法恢复，请再次点击红色按钮完成注销，或点击「取消」返回。
              </p>
            {/if}
          </div>
        {/if}
    </div>
  </div>
</div>

<style>
  .fb-backdrop {
    position: fixed;
    inset: 0;
    z-index: 1200;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .fb-dialog {
    width: min(560px, 100%);
    max-height: 86vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-card);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }
  .muted {
    color: var(--text-muted);
    font-size: 11.5px;
  }
  .fb-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .fb-title {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    color: var(--text-primary);
  }
  .fb-body {
    padding: 14px 16px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 12.5px;
  }
  .fb-gate {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
    padding: 14px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    color: var(--text-secondary);
    line-height: 1.6;
  }
  .fb-gate p {
    margin: 0;
  }
  .fb-user-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
  }
  .fb-user-name {
    font-weight: 600;
    color: var(--text-primary);
  }
  .fb-tabs {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .fb-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .fb-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .fb-input {
    width: 100%;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-canvas);
    color: var(--text-primary);
    font-size: 12.5px;
    box-sizing: border-box;
  }
  .fb-select {
    max-width: 170px;
  }
  .fb-textarea {
    resize: vertical;
  }
  .fb-stars {
    display: inline-flex;
    gap: 2px;
  }
  .fb-star {
    border: none;
    background: transparent;
    font-size: 18px;
    color: var(--text-muted);
    cursor: pointer;
    padding: 0 2px;
  }
  .fb-star.on {
    color: #f59e0b;
  }
  .fb-check {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-secondary);
    font-size: 12px;
  }
  .fb-actions {
    display: flex;
    justify-content: flex-end;
  }
  .fb-list-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .fb-empty {
    margin: 0;
    padding: 20px;
    text-align: center;
    color: var(--text-muted);
  }
  .fb-tickets {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .fb-ticket {
    padding: 10px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .fb-badge {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
  }
  .fb-ticket-title {
    font-weight: 600;
    color: var(--text-primary);
  }
  .fb-ticket-text {
    margin: 0;
    color: var(--text-secondary);
    white-space: pre-wrap;
    line-height: 1.5;
  }
  .fb-reply {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--brand-soft);
    border: 1px solid color-mix(in srgb, var(--brand-primary) 28%, transparent);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .fb-reply-head {
    display: flex;
    justify-content: space-between;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--brand-text);
  }
  .fb-danger-box {
    padding: 12px;
    border-radius: var(--radius-md);
    border: 1px solid color-mix(in srgb, var(--status-danger) 40%, transparent);
    background: var(--status-danger-bg);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .fb-danger-box p {
    margin: 0;
    color: var(--text-secondary);
    line-height: 1.5;
  }
  .fb-danger-box .fb-input {
    flex: 1;
    min-width: 200px;
  }
  .fb-danger-confirm {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--status-danger) !important;
  }
</style>
