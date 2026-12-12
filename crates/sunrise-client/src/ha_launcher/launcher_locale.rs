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
        "Language" => "Язык",
        "Launcher language" => "Язык лаунчера",
        "Match game" => "Как в игре",
        "Game language stays unchanged." => "Язык игры не изменится.",
        "Play" => "Играть",
        "Library" => "Библиотека",
        "Skins" => "Скины",
        "Settings" => "Настройки",
        "Edit HUD" => "Настроить HUD",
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
