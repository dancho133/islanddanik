# 03 — Design Lock и 16 Apple SF Hierarchical SVG-иконок

Данный документ представляет собой строгую дизайн-систему интерфейса, которая детально регламентирует оформление элементов в стиле Apple. Текст описывает фундаментальные визуальные стандарты

, включая точные параметры черного фона, тонких световых бликов, радиусы скругления и специфические шрифты с моноши-ринными цифрами. Архитектура интерфейса делится на 

четыре динамических состояния и раскрывается через три функциональные вкладки, управляющие воспроизведением музыки, зарядом гаджетов и файлами. Завершает концепцию утвержденный набор иконок

, использование которого является обязательным для сохранения целостности и фирменной стилистики продукта.

- Design Lock

- Визуальные правила

- Типографика интерфейса

- Состояния интерфейса

- SF иконки

Design Lock — Apple SF Hierarchical UI SystemDesign Lock — Apple SF Hierarchical UI SystemЖёсткие правила визуалаЖёсткие правила визуала

- Фон корпуса: чистый #000000, верхний блик inset 0 0.5px 0 rgba(255,255,255,0.16), контур 1px rgba(255,255,255,0.075), глубокая мягкая тень.

- Скругления: 9999px(Idle/Compact), 40px (Expanded Squircle).

- Типографика: -apple-system, BlinkMacSystemFont, "SF Pro Display", "Inter", font-feature-settings: "cv02","cv03","cv04","cv11", строго tabular-nums для всех чисел.

- 4 состояния: idle, compact, split, expanded.

- 3 вкладки в Expanded:1.Now Playing: обложка 52×52 (rounded-[14px]), 6-полосный эквалайзер, скраббер 5px, слева пилюля быстрого перехода к устройствам, по центру backward.fill / pause.fill / forward.fill, справа выезжающая на hover/wheel капсула громкости с 3-ступенчатыми волнами.2.Devices: 4 кольца заряда Apple Watch (r=18, stroke-width=3.4) с иконкой устройства внутри кольца и процентом снизу в tabular-nums.3.File Shelf:минималистичная зона drag-and-drop.

Список 16 утверждённых SF-иконок (запрещено менять на Lucide/wireframe)Список 16 утверждённых SF-иконок (запрещено менять на Lucide/wireframe)play.fill, pause.fill, backward.fill, forward.fill, speaker.wave.3.fill, speaker.slash.fill, airpodspro, headphones, magicmouse.fill, keyboard.fill, gamecontroller.fill, display, slider.horizontal.3, tray.and.arrow.down.fill, pin.fill, waveform.
