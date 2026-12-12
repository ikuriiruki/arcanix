# Arcanix Gallery · проверка Windows

Ветка `ikuri/arcanix-theme`, реализация `c7cf88e`. Проверена витрина. Полная оболочка и Fedora пока не проверены.

## Запуск

Выполнять из `iced-demo`. Старые демо сохранены до приёмки.

```powershell
cargo run --release --locked --bin arcanix-gallery
cargo run --release --locked --no-default-features --features software --bin arcanix-gallery
```

## Результаты

- `cargo test --locked` — 33 теста, включая старые демо.
- `cargo test --locked --no-default-features --features software` — 35 тестов. Два дополнительных теста выполняют операции на дереве iced при 1100×700.
- `cargo test --manifest-path vendor/iced_wgpu/Cargo.toml --lib clear_color --target-dir target` — 1 тест.
- `cargo fmt --check` и `cargo clippy --locked --bin arcanix-gallery --lib -- -D warnings` прошли.

## Снимки

Windows 11, сборка 26200, масштаб 125 %. На машине установлена NVIDIA GeForce RTX 5070, драйвер 32.0.16.2140. Снимки получены из буфера iced. Они не показывают обои за окном и не подтверждают визуальное качество композиции DWM.

| Экран | GPU 1280×800 | GPU 1100×700 | Eco 1280×800 | Eco 1100×700 |
|---|---|---|---|---|
| Основы | [PNG](arcanix-gallery/gpu-normal-0.png) | [PNG](arcanix-gallery/gpu-small-0.png) | [PNG](arcanix-gallery/eco-normal-0.png) | [PNG](arcanix-gallery/eco-small-0.png) |
| Элементы | [PNG](arcanix-gallery/gpu-normal-1.png) | [PNG](arcanix-gallery/gpu-small-1.png) | [PNG](arcanix-gallery/eco-normal-1.png) | [PNG](arcanix-gallery/eco-small-1.png) |
| Круговое меню | [PNG](arcanix-gallery/gpu-normal-2.png) | [PNG](arcanix-gallery/gpu-small-2.png) | [PNG](arcanix-gallery/eco-normal-2.png) | [PNG](arcanix-gallery/eco-small-2.png) |
| Примеры экранов | [PNG](arcanix-gallery/gpu-normal-3.png) | [PNG](arcanix-gallery/gpu-small-3.png) | [PNG](arcanix-gallery/eco-normal-3.png) | [PNG](arcanix-gallery/eco-small-3.png) |
| Анимации | [PNG](arcanix-gallery/gpu-normal-4.png) | [PNG](arcanix-gallery/gpu-small-4.png) | [PNG](arcanix-gallery/eco-normal-4.png) | [PNG](arcanix-gallery/eco-small-4.png) |
| Предупреждение | [PNG](arcanix-gallery/gpu-normal-5.png) | [PNG](arcanix-gallery/gpu-small-5.png) | [PNG](arcanix-gallery/eco-normal-5.png) | [PNG](arcanix-gallery/eco-small-5.png) |

Для воспроизведения добавить к команде запуска `--features theme-diagnostics -- --diagnose-theme`, для минимального окна дописать `--small`. В каталоге target появляются RGBA-буферы. Тестовая тема задаёт сиреневый акцент и нечитаемый красный. На предупреждении переключение на встроенную тему подтверждено во всех четырёх запусках. После 100 программных циклов в каждом запуске счётчики разбора встроенной темы, создания набора SVG, опроса ОС и создания фикстуры равны 1. Циклы вызывают update и view без ожидания отрисовки каждого кадра.

## Ограничения

Используется один общий виджет с режимами для кнопок, сегментов, слайдера, флажка, тумблера и холста. Значения темы хранятся в проверенных картах. Поддерживается встроенное семейство Medeo Sans. Для системного предупреждения размер значка фиксирован. Проверка стилей в исходниках эвристическая.

Полная приёмка требует проверки Fedora, ярких обоев, реального ввода и прокрутки, кадров на промежуточных состояниях, памяти при интерактивной нагрузке и затрат полной конфигурации оболочки. До этого сохранён исходный запуск по умолчанию.


## Предварительный замер RAM

Два варианта обычной release-сборки запущены параллельно на Windows на 305 секунд с запросом скрытого старта. Результаты относятся к разным вариантам витрины. Учитывается Working Set каждого процесса отдельно. Бинарники собраны до последних правок маски сегментов, именования иконок и валидации. [Сырые данные](windows-idle.csv.gz) и [сценарий повторного запуска](measure-idle.ps1).

| Рендер | Peak Working Set, байт | Последний замер, байт | Запас до лимита, байт | Максимальный интервал |
|---|---:|---:|---:|---:|
| GPU | 139 235 328 | 135 020 544 | 10 764 672 | 77 мс |
| Eco | 31 465 472 | 30 167 040 | 118 534 528 | 68 мс |

По 18 701 выборке на вариант. Приведён пиковый счётчик ОС. Есть интервалы больше 10 мс. Замер не включает трассу дочерних процессов, видеопамять и прирост DWM. Первый SVG отдельно не измерен. Простой витрины укладывается в 150 000 000 байт на этой машине. Статус бюджета полной оболочки — не проверено. При выпуске обязательно измерить максимум суммы одновременных Working Set или RSS всех компонентов при холодном старте, переходах режимов и работе штатных плагинов с магазином.
