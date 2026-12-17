import { useEffect, useState } from 'react';
import { Gamepad2 } from 'lucide-react';
import { sanitizeSteamImageUrl } from '../utils/url';

interface GameThumbnailProps {
  src: string;
  alt: string;
  className?: string;
  iconClassName?: string;
  showLabelOnFallback?: boolean;
}

export function GameThumbnail({
  src,
  alt,
  className = 'h-full w-full object-cover',
  iconClassName = 'h-8 w-8 text-slate-500',
  showLabelOnFallback = true,
}: GameThumbnailProps) {
  const [imgError, setImgError] = useState(false);
  const safeSrc = sanitizeSteamImageUrl(src);

  useEffect(() => {
    setImgError(false);
  }, [safeSrc]);

  if (!imgError && safeSrc) {
    return (
      <img
        src={safeSrc}
        alt={alt}
        loading="lazy"
        onError={() => setImgError(true)}
        className={className}
      />
    );
  }

  return (
    <div className="flex h-full w-full flex-col items-center justify-center gap-1.5 bg-gradient-to-br from-slate-800 via-slate-900 to-slate-950 px-2 text-center text-slate-400">
      <Gamepad2 className={iconClassName} />
      {showLabelOnFallback && (
        <span className="max-w-[90%] truncate text-[11px] font-semibold text-slate-300">
          {alt}
        </span>
      )}
    </div>
  );
}
