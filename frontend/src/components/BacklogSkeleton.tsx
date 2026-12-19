export function BacklogSkeleton() {
  return (
    <div className="animate-pulse space-y-6" role="status" aria-label="라이브러리 로딩 중">
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
        {Array.from({ length: 5 }).map((_, index) => (
          <div
            key={index}
            className="h-24 rounded-2xl border border-slate-800/80 bg-slate-900/70 p-4"
          >
            <div className="h-3 w-1/2 rounded bg-slate-800/70" />
            <div className="mt-3 h-6 w-3/4 rounded bg-slate-800/70" />
          </div>
        ))}
      </div>

      <div className="h-16 rounded-2xl border border-slate-800/80 bg-slate-900/70" />

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {Array.from({ length: 8 }).map((_, index) => (
          <div
            key={index}
            className="overflow-hidden rounded-2xl border border-slate-800/80 bg-slate-900/70"
          >
            <div className="h-36 w-full bg-slate-800/70" />
            <div className="space-y-2 p-4">
              <div className="h-4 w-3/4 rounded bg-slate-800/70" />
              <div className="h-3 w-1/2 rounded bg-slate-800/70" />
              <div className="h-3 w-2/3 rounded bg-slate-800/70" />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}