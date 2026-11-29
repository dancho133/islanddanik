import React from 'react';

export interface IconProps {
  size?: number;
  className?: string;
  style?: React.CSSProperties;
}

export const SFIconPlay: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path d="M7.8 5.26c0-1.15 1.24-1.87 2.24-1.3l9.56 5.48c1 .57 1 2.01 0 2.58l-9.56 5.48c-1 .57-2.24-.15-2.24-1.3V5.26Z" />
  </svg>
);

export const SFIconPause: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <rect x="5.75" y="4.5" width="4.75" height="15" rx="1.9" />
    <rect x="13.5" y="4.5" width="4.75" height="15" rx="1.9" />
  </svg>
);

export const SFIconPrev: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path d="M11.65 7.45c0-.94-1.02-1.52-1.83-1.04L3.08 10.96c-.78.46-.78 1.62 0 2.08l6.74 4.55c.81.48 1.83-.1 1.83-1.04V7.45Z" />
    <path d="M21 7.45c0-.94-1.02-1.52-1.83-1.04l-6.74 4.55c-.78.46-.78 1.62 0 2.08l6.74 4.55c.81.48 1.83-.1 1.83-1.04V7.45Z" />
  </svg>
);

export const SFIconNext: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path d="M12.35 7.45c0-.94 1.02-1.52 1.83-1.04l6.74 4.55c.78.46.78 1.62 0 2.08l-6.74 4.55c-.81.48-1.83-.1-1.83-1.04V7.45Z" />
    <path d="M3 7.45c0-.94 1.02-1.52 1.83-1.04l6.74 4.55c.78.46.78 1.62 0 2.08l-6.74 4.55C4.02 18.07 3 17.49 3 16.55V7.45Z" />
  </svg>
);

export const SFIconVolume3: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path
      d="M10.4 5.75 6.35 9.1H3.6c-.88 0-1.6.72-1.6 1.6v2.6c0 .88.72 1.6 1.6 1.6h2.75l4.05 3.35c.78.64 1.95.08 1.95-.93V6.68c0-1.01-1.17-1.57-1.95-.93Z"
      fill="currentColor"
    />
    <path d="M14.7 9.65a3.5 3.5 0 0 1 0 4.7" stroke="currentColor" strokeWidth="1.95" strokeLinecap="round" />
    <path d="M17.2 7.5a6.4 6.4 0 0 1 0 9" stroke="currentColor" strokeOpacity="0.65" strokeWidth="1.95" strokeLinecap="round" />
    <path d="M19.7 5.35a9.35 9.35 0 0 1 0 13.3" stroke="currentColor" strokeOpacity="0.34" strokeWidth="1.95" strokeLinecap="round" />
  </svg>
);

export const SFIconVolumeMute: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path
      d="M10.4 5.75 6.35 9.1H3.6c-.88 0-1.6.72-1.6 1.6v2.6c0 .88.72 1.6 1.6 1.6h2.75l4.05 3.35c.78.64 1.95.08 1.95-.93V6.68c0-1.01-1.17-1.57-1.95-.93Z"
      fill="currentColor"
      fillOpacity="0.45"
    />
    <path d="m15.75 9.25 5.5 5.5M21.25 9.25l-5.5 5.5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
  </svg>
);

export const SFIconAirPods: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path d="M7.2 5.25c-2.3 0-4.1 1.72-4.1 3.95 0 2.08 1.56 3.74 3.6 3.92l.35 4.88c.05.72.65 1.25 1.37 1.25.76 0 1.35-.64 1.29-1.4l-.45-5.65c1.12-.72 1.84-1.92 1.84-3.3 0-2.05-1.7-3.65-3.9-3.65Zm-.55 4.85a1.15 1.15 0 1 1 0-2.3 1.15 1.15 0 0 1 0 2.3Z" />
    <path d="M16.8 5.25c2.3 0 4.1 1.72 4.1 3.95 0 2.08-1.56 3.74-3.6 3.92l-.35 4.88c-.05.72-.65 1.25-1.37 1.25-.76 0-1.35-.64-1.29-1.4l.45-5.65c-1.12-.72-1.84-1.92-1.84-3.3 0-2.05 1.7-3.65 3.9-3.65Zm.55 4.85a1.15 1.15 0 1 0 0-2.3 1.15 1.15 0 0 0 0 2.3Z" fillOpacity="0.72" />
  </svg>
);

export const SFIconHeadphones: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path d="M4.25 13.5v-1A7.75 7.75 0 0 1 19.75 12.5v1" stroke="currentColor" strokeOpacity="0.45" strokeWidth="2.3" strokeLinecap="round" />
    <rect x="2.75" y="12" width="4.5" height="7.75" rx="2.25" fill="currentColor" />
    <rect x="16.75" y="12" width="4.5" height="7.75" rx="2.25" fill="currentColor" />
  </svg>
);

export const SFIconMouse: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <rect x="6.25" y="2.75" width="11.5" height="18.5" rx="5.75" fill="currentColor" fillOpacity="0.28" />
    <rect x="6.25" y="2.75" width="11.5" height="18.5" rx="5.75" stroke="currentColor" strokeWidth="1.65" />
    <rect x="11" y="6.25" width="2" height="4.25" rx="1" fill="currentColor" />
  </svg>
);

export const SFIconKeyboard: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <rect x="2" y="5.5" width="20" height="13" rx="3.2" fill="currentColor" fillOpacity="0.26" />
    <rect x="5" y="8.5" width="2.2" height="2.2" rx="0.7" fill="currentColor" />
    <rect x="8.8" y="8.5" width="2.2" height="2.2" rx="0.7" fill="currentColor" />
    <rect x="12.6" y="8.5" width="2.2" height="2.2" rx="0.7" fill="currentColor" />
    <rect x="16.4" y="8.5" width="2.6" height="2.2" rx="0.7" fill="currentColor" />
    <rect x="5" y="12.2" width="2.2" height="2.2" rx="0.7" fill="currentColor" fillOpacity="0.7" />
    <rect x="16.8" y="12.2" width="2.2" height="2.2" rx="0.7" fill="currentColor" fillOpacity="0.7" />
    <rect x="8.3" y="13.2" width="7.4" height="2.1" rx="1.05" fill="currentColor" />
  </svg>
);

export const SFIconGamepad: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path
      d="M7.3 6.5h9.4c2.3 0 4.2 1.72 4.5 4.02l.55 4.18c.24 1.8-1.15 3.3-2.95 3.3-.82 0-1.6-.34-2.16-.92l-1.36-1.42c-.45-.47-1.08-.74-1.74-.74h-3.08c-.66 0-1.29.27-1.74.74l-1.36 1.42c-.56.58-1.34.92-2.16.92-1.8 0-3.19-1.5-2.95-3.3l.55-4.18C3.1 8.22 5 6.5 7.3 6.5Z"
      fill="currentColor"
      fillOpacity="0.28"
    />
    <path
      d="M7.3 6.5h9.4c2.3 0 4.2 1.72 4.5 4.02l.55 4.18c.24 1.8-1.15 3.3-2.95 3.3-.82 0-1.6-.34-2.16-.92l-1.36-1.42c-.45-.47-1.08-.74-1.74-.74h-3.08c-.66 0-1.29.27-1.74.74l-1.36 1.42c-.56.58-1.34.92-2.16.92-1.8 0-3.19-1.5-2.95-3.3l.55-4.18C3.1 8.22 5 6.5 7.3 6.5Z"
      stroke="currentColor"
      strokeWidth="1.55"
      strokeLinejoin="round"
    />
    <path d="M6.4 11.4h3.6M8.2 9.6v3.6" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" />
    <circle cx="15.35" cy="10.35" r="1.05" fill="currentColor" />
    <circle cx="17.45" cy="12.35" r="1.05" fill="currentColor" />
  </svg>
);

export const SFIconDisplay: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <rect x="2.5" y="4" width="19" height="12.5" rx="2.75" fill="currentColor" fillOpacity="0.26" />
    <rect x="2.5" y="4" width="19" height="12.5" rx="2.75" stroke="currentColor" strokeWidth="1.65" />
    <path d="M10.5 16.5h3l.6 3.25H9.9l.6-3.25Z" fill="currentColor" fillOpacity="0.65" />
    <rect x="7.75" y="19.25" width="8.5" height="1.75" rx="0.88" fill="currentColor" />
  </svg>
);

export const SFIconSliders: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <rect x="3" y="6.1" width="18" height="1.8" rx="0.9" fill="currentColor" fillOpacity="0.32" />
    <circle cx="15.5" cy="7" r="2.5" fill="currentColor" />
    <rect x="3" y="11.1" width="18" height="1.8" rx="0.9" fill="currentColor" fillOpacity="0.32" />
    <circle cx="8.5" cy="12" r="2.5" fill="currentColor" />
    <rect x="3" y="16.1" width="18" height="1.8" rx="0.9" fill="currentColor" fillOpacity="0.32" />
    <circle cx="14" cy="17" r="2.5" fill="currentColor" />
  </svg>
);

export const SFIconShelf: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path
      d="M3.25 13.5h4.4c.5 0 .93.31 1.1.78a3.45 3.45 0 0 0 6.5 0c.17-.47.6-.78 1.1-.78h4.4v3.4A3.1 3.1 0 0 1 17.65 20H6.35a3.1 3.1 0 0 1-3.1-3.1v-3.4Z"
      fill="currentColor"
      fillOpacity="0.34"
    />
    <path d="M12 4.25v9.25m0 0-3.35-3.35M12 13.5l3.35-3.35" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

export const SFIconPin: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <path
      d="m14.2 3.8 6 6c.42.42.42 1.1 0 1.52l-.8.8c-.35.35-.88.44-1.32.22l-.58-.29-3.1 3.1.48 2.18c.12.52-.04 1.06-.42 1.44l-.46.46a.9.9 0 0 1-1.28 0l-7.95-7.95a.9.9 0 0 1 0-1.28l.46-.46c.38-.38.92-.54 1.44-.42l2.18.48 3.1-3.1-.29-.58a1.1 1.1 0 0 1 .22-1.32l.8-.8c.42-.42 1.1-.42 1.52 0Z"
      fill="currentColor"
    />
    <path d="M8.75 15.25 4.2 19.8" stroke="currentColor" strokeOpacity="0.55" strokeWidth="2.1" strokeLinecap="round" />
  </svg>
);

export const SFIconWaveform: React.FC<IconProps> = ({ size = 24, className = '', style }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
    className={className}
    style={style}
  >
    <rect x="3" y="10" width="2.4" height="4" rx="1.2" fillOpacity="0.45" />
    <rect x="7" y="6.5" width="2.4" height="11" rx="1.2" fillOpacity="0.8" />
    <rect x="11" y="3.5" width="2.4" height="17" rx="1.2" />
    <rect x="15" y="7.5" width="2.4" height="9" rx="1.2" fillOpacity="0.8" />
    <rect x="19" y="10" width="2.4" height="4" rx="1.2" fillOpacity="0.45" />
  </svg>
);

export interface SFIconMeta {
  id: string;
  name: string;
  sf: string;
  Component: React.FC<IconProps>;
}

export const ALL_16_SF_ICONS: SFIconMeta[] = [
  { id: 'play', name: 'Play', sf: 'play.fill', Component: SFIconPlay },
  { id: 'pause', name: 'Pause', sf: 'pause.fill', Component: SFIconPause },
  { id: 'prev', name: 'Backward', sf: 'backward.fill', Component: SFIconPrev },
  { id: 'next', name: 'Forward', sf: 'forward.fill', Component: SFIconNext },
  { id: 'volume-3', name: 'Volume (3-Tier)', sf: 'speaker.wave.3.fill', Component: SFIconVolume3 },
  { id: 'volume-mute', name: 'Volume Mute', sf: 'speaker.slash.fill', Component: SFIconVolumeMute },
  { id: 'airpods', name: 'AirPods Pro', sf: 'airpodspro', Component: SFIconAirPods },
  { id: 'headphones', name: 'Headphones', sf: 'headphones', Component: SFIconHeadphones },
  { id: 'mouse', name: 'Magic Mouse', sf: 'magicmouse.fill', Component: SFIconMouse },
  { id: 'keyboard', name: 'Keyboard', sf: 'keyboard.fill', Component: SFIconKeyboard },
  { id: 'gamepad', name: 'Game Controller', sf: 'gamecontroller.fill', Component: SFIconGamepad },
  { id: 'display', name: 'Studio Display', sf: 'display', Component: SFIconDisplay },
  { id: 'sliders', name: 'Customize', sf: 'slider.horizontal.3', Component: SFIconSliders },
  { id: 'shelf', name: 'File Shelf', sf: 'tray.and.arrow.down.fill', Component: SFIconShelf },
  { id: 'pin', name: 'Pin Island', sf: 'pin.fill', Component: SFIconPin },
  { id: 'waveform', name: 'Live Waveform', sf: 'waveform', Component: SFIconWaveform },
];
