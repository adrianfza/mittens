/* wheel.exe <delta> <times>: turns the wheel under the pointer by less than a notch, which xdotool can't. */
#include <stdlib.h>
#include <windows.h>

int main(int argc, char **argv)
{
    HWND window = FindWindowW(L"mittens-terminal", NULL);
    POINT at;
    if (argc < 3 || !window || !GetCursorPos(&at))
        return 1;
    WPARAM turn = MAKEWPARAM(0, (WORD)(SHORT)atoi(argv[1]));
    for (int i = atoi(argv[2]); i > 0; i--)
        PostMessageW(window, WM_MOUSEWHEEL, turn, MAKELPARAM(at.x, at.y));
    return 0;
}
