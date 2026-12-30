/* hotkey.exe: presses the drop-down key of the running window, even when it is hidden. */
#include <windows.h>

int main(void)
{
    HWND window = FindWindowW(L"mittens-terminal", NULL);
    return window && PostMessageW(window, WM_HOTKEY, 1, 0) ? 0 : 1;
}
