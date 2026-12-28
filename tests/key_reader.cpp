// Disposable local stand-in. No model, server, network or actual session key.
#include <fstream>
#include <iostream>
#include <string>
#include <windows.h>

int main(int argc, char** argv) {
    if (argc == 2 && std::string(argv[1]) == "--wait") {
        Sleep(12000);
        return 1;
    }
    if (argc != 3 || std::string(argv[1]) != "--api-key-file") return 2;
    if (std::string(argv[2]).find(R"(\\.\pipe\OfflineVault-)") != 0) return 3;
    std::ifstream input(argv[2]);
    if (!input.is_open()) return 4;
    std::string line;
    if (!std::getline(input, line) || line != std::string(64, 'a')) return 5;
    if (std::getline(input, line)) return 6;
    return 0;
}
