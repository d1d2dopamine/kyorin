//! Launcher labels are needed before game resources and language packs are loaded.
//! Keep the UI preference independent of the language published to the running game.
use std::cell::Cell;

thread_local! {
    static RUSSIAN: Cell<bool> = const { Cell::new(false) };
}

fn russian(code: &str) -> bool {
    let code = code.trim();
    code.eq_ignore_ascii_case("ru")
        || code.eq_ignore_ascii_case("ru_ru")
        || code.eq_ignore_ascii_case("ru-ru")
}

pub fn is_ru() -> bool {
    RUSSIAN.get()
}

pub fn set(code: &str) {
    RUSSIAN.set(russian(code));
}

pub fn tr(label: &str) -> &str {
    if !is_ru() {
        return label;
    }
    match label {
        "Use an account that owns Minecraft: Java Edition." => "Нужен аккаунт с Minecraft: Java Edition.",
        "Minecraft: Java Edition required" => "Нужна Minecraft: Java Edition",
        "Accounts" => "Аккаунты",
        "Choose a sign-in method" => "Выберите способ входа",
        "Saved accounts" => "Мои аккаунты",
        "Select an account to switch" => "Выберите аккаунт",
        "Sign in at authserver.ely.by" => "Вход через authserver.ely.by",
        "Offline profile" => "Локальный профиль",
        "Single-player and LAN only" => "Одиночная игра и локальная сеть",
        "Microsoft account" => "Аккаунт Microsoft",
        "Xbox and Minecraft" => "Xbox и Minecraft",
        "Ely.by account" => "Аккаунт Ely.by",
        "Offline" => "Без сети",
        "Single-player and LAN" => "Одиночная игра и локальная сеть",
        "Switch account" => "Сменить аккаунт",
        "Offline player" => "Игрок без сети",
        "No saved accounts" => "Сохранённых аккаунтов нет",
        "Add account" => "Добавить аккаунт",
        "Username or email" => "Логин или почта",
        "Password" => "Пароль",
        "Two-factor code (optional)" => "Код 2FA (если включён)",
        "Player name" => "Имя игрока",
        "Done editing" => "Готово",
        "Use offline account" => "Играть без сети",
        "Signing in..." => "Вход…",
        "Sign in to Ely.by" => "Войти в Ely.by",
        "Requesting a sign-in code..." => "Получаем код входа…",
        "Enter this code in your browser." => "Введите этот код в браузере.",
        "Your account is saved on this device." => "Аккаунт сохранён на устройстве.",
        "Sign in on the Microsoft website." => "Войдите на сайте Microsoft.",
        "Request Minecraft API approval" => "Запросить доступ к API Minecraft",
        "Copy code and open browser" => "Скопировать код и перейти",
        "Restart browser sign-in" => "Повторить вход в браузере",
        "Switch Microsoft account" => "Сменить аккаунт Microsoft",
        "Sign in with browser" => "Войти через браузер",
        "Copy code" => "Скопировать",
        "Device code" => "Код входа",
        "Sign out" => "Выйти",
        "Offline / Sign in" => "Без сети / Войти",
        "Signed out. Offline play is available." => "Вы вышли. Можно играть без сети.",
        "Code copied. Paste it on the Microsoft page." => "Код скопирован. Вставьте его на сайте Microsoft.",
        "Could not copy the code. Try again." => "Код не скопирован. Попробуйте ещё раз.",
        "Register our Microsoft public client application first, then enter its client ID." => "Зарегистрируйте клиент Microsoft и укажите его ID.",
        "Choose profile" => "Выберите профиль",
        "Default profile" => "Основной профиль",
        "Local profile" => "Локальный профиль",
        "New profile" => "Новый профиль",
        "Create profile" => "Создать профиль",
        "Separate saves and settings" => "Отдельные миры и настройки",
        "Delete profile?" => "Удалить профиль?",
        "Deletes its worlds, mods, packs and settings. This cannot be undone." => "Все миры и файлы исчезнут навсегда.",
        "Back to the profiles" => "К списку профилей",
        "Delete profile" => "Удалить профиль",
        "After installation" => "После установки",
        "Choose what opens next." => "Что открыть после загрузки?",
        "Your choice starts the download." => "Выбор запустит загрузку.",
        "Open launcher" => "Открыть лаунчер",
        "Start game" => "Запустить игру",
        "Language" => "Язык",
        "Launcher language" => "Язык лаунчера",
        "Match game" => "Как в игре",
        "Game language stays unchanged." => "Язык игры не изменится.",
        "Play" => "Играть",
        "Library" => "Библиотека",
        "Skins" => "Скины",
        "Settings" => "Настройки",
        "Edit HUD" => "Правка HUD",
        "Starting Minecraft…" => "Запуск Minecraft…",
        "Opening setup…" => "Открываем установку…",
        "Sign in to play" => "Войдите, чтобы играть",
        "Launch failed" => "Не удалось запустить игру",
        "Download game files to play" => "Сначала скачайте файлы игры",
        "Sign in" => "Войти",
        "Try again" => "Повторить",
        "Set up Kyorin" => "Установить Kyorin",
        "Profile" => "Профиль",
        "Checking saves…" => "Ищем сохранения…",
        "No saves found" => "Нет сохранений",
        "Latest save" => "Последнее сохранение",
        "Backups" => "Копии",
        "Benchmark" => "Тест",
        "Disable shader" => "Отключить шейдер",
        "Downloading…" => "Загрузка…",
        "Update APK" => "Обновить APK",
        "Close" => "Закрыть",
        "Back" => "Назад",
        "Cancel" => "Отмена",
        "Save" => "Сохранить",
        "Delete" => "Удалить",
        "Export" => "Экспорт",
        "Import" => "Импорт",
        "Search" => "Найти",
        "Install" => "Установить",
        "Retry" => "Повторить",
        "Enable" => "Включить",
        "Disable" => "Отключить",
        "Pause" => "Пауза",
        "Resume" => "Продолжить",
        "Next" => "Далее",
        "Previous" => "Назад",
        "Done" => "Готово",
        "Video" => "Видео",
        "Renderer, resolution and frame rate" => "Графика, разрешение и частота кадров",
        "Controls" => "Управление",
        "Touch, keyboard and gamepad" => "Касания, клавиатура и геймпад",
        "Move and resize touch controls" => "Положение и размер кнопок",
        "Launcher" => "Лаунчер",
        "Profiles, sound and appearance" => "Профили, звук и оформление",
        "Account" => "Аккаунт",
        "Sign in or switch accounts" => "Войти или сменить аккаунт",
        "Diagnostics" => "Диагностика",
        "Reports, benchmarks and saves" => "Отчёты, тесты и сохранения",
        "Experimental" => "Эксперименты",
        "Features still in testing" => "Функции на этапе проверки",
        "Video Settings" => "Настройки видео",
        "Launcher Settings" => "Настройки лаунчера",
        "Theme Customization" => "Настройка темы",
        "Controls & HUD Layout" => "Управление и HUD",
        "Diagnostics & Logs" => "Диагностика и журналы",
        "Installed" => "Установлено",
        "Mine" => "Мои",
        "Mods" => "Моды",
        "Packs" => "Паки",
        "Resource packs" => "Ресурспаки",
        "Shaders" => "Шейдеры",
        "Files" => "Файлы",
        "Folder" => "Папка",
        "Search mods or paste a .smod link" => "Поиск модов или ссылка .smod",
        "Search shaders" => "Поиск шейдеров",
        "Search resource packs" => "Поиск ресурспаков",
        "Import .smod" => "Импорт .smod",
        "Searching…" => "Поиск…",
        "Tap Import .smod to download this mod." => "Нажмите «Импорт .smod».",
        "No more results." => "Больше ничего нет.",
        "No items available." => "Список пуст.",
        "No matches. Try another name." => "Ничего не найдено.",
        "Built in" => "Встроено",
        "Unsupported" => "Недоступно",
        "Search installed" => "Поиск по установленным",
        "All" => "Все",
        "All types" => "Все типы",
        "Name" => "Имя",
        "Status" => "Статус",
        "Size" => "Размер",
        "Type" => "Тип",
        "Sort: Name" => "По имени",
        "Sort: Type" => "По типу",
        "Sort: Size" => "По размеру",
        "Sort: Status" => "По статусу",
        "No add-ons installed" => "Нет дополнений",
        "Pick a type and import a file." => "Выберите тип и добавьте файл.",
        "No matches" => "Ничего не найдено",
        "Change the name or file type." => "Измените имя или тип файла.",
        "Browse mods" => "Перейти к модам",
        "Browse resource packs" => "Найти ресурспаки",
        "Browse shaders" => "Найти шейдеры",
        "Install compatible version" => "Установить совместимую версию",
        "About Project" => "О проекте",
        "Screenshots" => "Снимки экрана",
        "Release details" => "Сведения о версии",
        "Root" => "Корень",
        "Worlds" => "Миры",
        "Reports" => "Отчёты",
        "Shots" => "Снимки",
        "Clear" => "Сброс",
        "Copy" => "Копия",
        "Cut" => "Вырезать",
        "Paste" => "Вставить",
        "Rename" => "Переименовать",
        "Details" => "Сведения",
        "Info" => "Инфо",
        "+ Folder" => "+ Папка",
        "This folder is empty" => "Папка пуста",
        "Confirm Delete" => "Удалить",
        "Save Name" => "Сохранить",
        "Create Folder" => "Создать",
        "Rename File or Folder" => "Изменить имя",
        "Create New Folder" => "Новая папка",
        "Enter new filename" => "Новое имя файла",
        "Enter folder name" => "Имя папки",
        "FOLDER NAME" => "Имя папки",
        "NEW NAME" => "Новое имя",
        "Results changed. Open the project again." => "Список изменился. Откройте проект заново.",
        "No additional description available." => "Описание отсутствует.",
        _ => label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_locale_and_readable_fallback() {
        for code in ["ru_RU", "ru", "ru-ru", "RU_ru"] {
            set(code);
            assert_eq!(tr("Play"), "Играть");
            assert_eq!(tr("untouched"), "untouched");
        }
        for code in ["en_US", "", "rubbish", "de_DE", "ru-fake"] {
            set(code);
            assert_eq!(tr("Play"), "Play");
        }
    }
}
