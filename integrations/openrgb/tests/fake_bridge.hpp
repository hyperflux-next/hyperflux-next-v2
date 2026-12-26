// SPDX-License-Identifier: GPL-2.0-only
//
// The bridge's side of a connection, for tests that script its answers.

#pragma once

#include <hyperflux/wire.hpp>

#include <sys/socket.h>
#include <unistd.h>

#include <string>

namespace hyperflux::openrgb
{

enum class Reply { Send, Ignore, HangUp };

inline bool read_exact(int fd, char* data, std::size_t size)
{
    for(std::size_t got = 0; got < size;)
    {
        const ssize_t n = ::recv(fd, data + got, size - got, 0);
        if(n <= 0)
            return false;
        got += static_cast<std::size_t>(n);
    }
    return true;
}

inline void write_frame(int fd, const std::string& payload)
{
    const auto size = static_cast<std::uint32_t>(payload.size());
    std::string frame {static_cast<char>(size >> 24), static_cast<char>(size >> 16), static_cast<char>(size >> 8),
                       static_cast<char>(size)};
    ::send(fd, (frame + payload).data(), frame.size() + payload.size(), MSG_NOSIGNAL);
}

// The result of a transact the device answered with `status`.
inline wire::Json matched(const wire::Json& request, std::uint8_t status)
{
    auto response = wire::parse_report(request["params"]["report"].get<std::string>()).value();
    response[0] = status;
    return {{"outcome", "matched"}, {"response", wire::hex(response)}, {"code", nullptr}};
}

// Serves `fd` until the client leaves. answer(request, result) fills in the
// result, which starts out as an empty object.
template<typename Answer>
void serve(int fd, Answer answer)
{
    unsigned char prefix[4];
    while(read_exact(fd, reinterpret_cast<char*>(prefix), 4))
    {
        std::string payload((std::size_t {prefix[0]} << 24) | (prefix[1] << 16) | (prefix[2] << 8) | prefix[3], '\0');
        if(!read_exact(fd, payload.data(), payload.size()))
            break;
        const auto request = wire::Json::parse(payload);
        wire::Json result = wire::Json::object();
        const Reply reply = answer(request, result);
        if(reply == Reply::HangUp)
            break;
        if(reply == Reply::Send)
            write_frame(fd, wire::Json {{"id", request["id"]}, {"result", result}}.dump());
    }
    ::close(fd);
}

} // namespace hyperflux::openrgb
