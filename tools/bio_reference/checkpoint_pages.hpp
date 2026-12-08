// Lossless checkpoint storage. Keep each distinct page once, and represent an
// image by its differences from the initial snapshot, including the four SRAMs.
#pragma once
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <vector>

class CheckpointPages {
    static constexpr size_t page_size = 256;
    std::string initial;
    std::unordered_map<std::string, uint32_t> ids;
    std::vector<const std::string*> pages;
    std::vector<uint32_t> recent;

public:
    std::string encode(const std::string& image) {
        if (initial.empty()) {
            initial = image;
            recent.resize((initial.size() + page_size - 1) / page_size, UINT32_MAX);
            if (recent.size() > UINT32_MAX) throw std::runtime_error("checkpoint too large");
        }
        if (image.size() != initial.size()) throw std::runtime_error("checkpoint size changed");
        std::string key;
        for (size_t offset = 0; offset < image.size(); offset += page_size) {
            const size_t length = std::min(page_size, image.size() - offset);
            const char* bytes = image.data() + offset;
            if (std::memcmp(bytes, initial.data() + offset, length) == 0) continue;
            uint32_t index = offset / page_size;
            auto& id = recent[index];
            if (id == UINT32_MAX || pages[id]->size() != length ||
                    std::memcmp(bytes, pages[id]->data(), length) != 0) {
                if (pages.size() == UINT32_MAX) throw std::runtime_error("too many checkpoint pages");
                auto [it, fresh] = ids.emplace(std::string(bytes, length), pages.size());
                if (fresh) pages.push_back(&it->first);
                id = it->second;
            }
            key.append(reinterpret_cast<const char*>(&index), sizeof(index));
            key.append(reinterpret_cast<const char*>(&id), sizeof(id));
        }
        return key;
    }

    size_t restore(const std::string& key, size_t length, char* dest, size_t capacity) const {
        constexpr size_t word = sizeof(uint32_t);
        if (initial.size() > capacity || length % (2 * word))
            throw std::runtime_error("invalid checkpoint key");
        std::memcpy(dest, initial.data(), initial.size());
        for (size_t i = 0; i < length; i += 2 * word) {
            uint32_t index, id;
            std::memcpy(&index, key.data() + i, word);
            std::memcpy(&id, key.data() + i + word, word);
            auto& page = *pages.at(id);
            const size_t offset = size_t(index) * page_size;
            if (offset + page.size() > initial.size()) throw std::runtime_error("invalid page offset");
            std::memcpy(dest + offset, page.data(), page.size());
        }
        return initial.size();
    }
};
