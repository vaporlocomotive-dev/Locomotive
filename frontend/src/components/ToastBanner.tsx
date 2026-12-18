import { useEffect } from 'react';
import { RotateCcw, X } from 'lucide-react';

interface ToastBannerProps {
  message: string | null;
  undoLabel?: string;
  onUndo?: () => void;
  onDismiss: () => void;
}

export function ToastBanner({
  message,
  undoLabel = '실행 취소',
  onUndo,
  onDismiss,
}: ToastBannerProps) {
  useEffect(() => {
    if (!message) return;
    const timer = window.setTimeout(onDismiss, 4500);
    return () => window.clearTimeout(timer);
  }, [message, onDismiss]);

  if (!message) return null;

  return (
    <div
      role="status"
      aria-live="polite"
      className="fixed bottom-5 right-5 z-50 flex max-w-md items-center gap-3 rounded-2xl border border-slate-700/80 bg-slate-900/95 px-4 py-3 text-xs font-medium text-slate-100 shadow-2xl shadow-black/60 backdrop-blur-md"
    >
      <span className="flex-1">{message}</span>
      {onUndo && (
        <button
          type="button"
          onClick={() => {
            onUndo();
            onDismiss();
          }}
          className="inline-flex shrink-0 items-center gap-1 rounded-lg bg-sky-500 px-2.5 py-1 text-xs font-bold text-slate-950 transition hover:bg-sky-400"
        >
          <RotateCcw className="h-3 w-3" />
          {undoLabel}
        </button>
      )}
      <button
        type="button"
        onClick={onDismiss}
        aria-label="알림 닫기"
        className="rounded-md p-1 text-slate-400 transition hover:bg-slate-800 hover:text-white"
      >
        <X className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}
