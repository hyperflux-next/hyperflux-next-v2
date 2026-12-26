// SPDX-License-Identifier: GPL-2.0-only
//
// The route session against a scripted bridge: one lease per burst, no
// resends, and the hidapi functions OpenRGB's RazerController calls.

#include "check.hpp"

#include "fake_bridge.hpp"
#include "hidapi.h"
#include "route_session.hpp"

#include <thread>
#include <vector>

using namespace hyperflux;
using namespace hyperflux::openrgb;
using namespace std::chrono_literals;
using Clock = std::chrono::steady_clock;

namespace
{

constexpr const char* token = "3f9a6c1e8b2d47f0a5c3e9b1d6f2a8c4e7b0d3f6a9c2e5b8d1f4a7c0e3b6d9f2";

class FakeBridge
{
public:
    enum class Transact { Matched, NotSent, Hang, Hangup };

    std::atomic<int> busy {0}; // this many times
    std::atomic<Transact> transact {Transact::Matched};
    std::atomic<int> connects {0};

    ~FakeBridge()
    {
        for(auto& thread : threads_)
            thread.join();
    }

    RouteSession::Connect connector()
    {
        return [this]
        {
            int fds[2];
            ::socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, fds);
            ++connects;
            threads_.emplace_back(
                [this, fd = fds[1]]
                { serve(fd, [this](const auto& request, auto& result) { return answer(request, result); }); });
            return Client::handshake(fds[0], {"openrgb-test", "OpenRGB", {"native-routes"}, {}, 2000ms});
        };
    }

    std::vector<std::string> methods()
    {
        std::lock_guard lock(mutex_);
        std::vector<std::string> result;
        for(const auto& [method, when] : log_)
            result.push_back(method);
        return result;
    }

    Clock::time_point when(const std::string& method, bool last = true)
    {
        std::lock_guard lock(mutex_);
        Clock::time_point found {};
        for(const auto& [name, time] : log_)
            if(name == method && (last || found == Clock::time_point {}))
                found = time;
        return found;
    }

private:
    Reply answer(const wire::Json& request, wire::Json& result)
    {
        const auto method = request["method"].get<std::string>();
        {
            std::lock_guard lock(mutex_);
            log_.emplace_back(method, Clock::now());
        }
        if(method == "hello")
            result = {{"version", 1}, {"server_instance_id", "bridge-test"}, {"bridge_version", "1.0.0"},
                      {"features", {"native-routes"}}};
        else if(method == "acquire-lease" && busy-- > 0)
            result = {{"outcome", "busy"}, {"lease_id", nullptr}, {"expires_ms", nullptr}, {"holder", "OpenRazer"}};
        else if(method == "acquire-lease")
            result = {{"outcome", "granted"}, {"lease_id", "lease-1"}, {"expires_ms", "99"}, {"holder", nullptr}};
        else if(method == "transact" && transact == Transact::Hang)
            return Reply::Ignore;
        else if(method == "transact" && transact == Transact::Hangup)
            return Reply::HangUp;
        else if(method == "transact" && transact == Transact::NotSent)
            result = {{"outcome", "not-sent"}, {"response", nullptr}, {"code", "HFX-109"}};
        else if(method == "transact")
            result = matched(request, 0x02);
        return Reply::Send;
    }

    std::mutex mutex_;
    std::vector<std::pair<std::string, Clock::time_point>> log_;
    std::vector<std::thread> threads_;
};

Report query(std::uint8_t command)
{
    Report report {};
    report[1] = 0x1f;
    report[5] = 2;
    report[6] = 0x07;
    report[7] = command;
    return report;
}

void a_burst_holds_one_lease()
{
    FakeBridge bridge;
    RouteSession session(bridge.connector(), token);
    for(std::uint8_t command : {0x80, 0x84, 0x80})
    {
        const auto response = session.exchange(query(command));
        CHECK(response && (*response)[0] == 0x02 && (*response)[7] == command);
    }
    std::this_thread::sleep_for(150ms);
    using List = std::vector<std::string>;
    CHECK(bridge.methods() == (List {"hello", "acquire-lease", "transact", "transact", "transact", "release-lease"}));
    // Given back after the burst went quiet, not after each report.
    CHECK(bridge.when("release-lease") - bridge.when("transact") >= 20ms);
    CHECK(bridge.connects == 1);
}

void refused_report_frees_device()
{
    FakeBridge bridge;
    bridge.transact = FakeBridge::Transact::NotSent;
    RouteSession session(bridge.connector(), token);
    CHECK(!session.exchange(query(0x80)));
    using List = std::vector<std::string>;
    CHECK(bridge.methods() == (List {"hello", "acquire-lease", "transact", "release-lease"}));
}

void busy_device_is_asked_again()
{
    FakeBridge bridge;
    bridge.busy = 3;
    RouteSession session(bridge.connector(), token);
    CHECK(session.exchange(query(0x80)));
}

void busy_device_left_alone()
{
    FakeBridge bridge;
    bridge.busy = 1'000;
    RouteSession session(bridge.connector(), token);
    const auto started = Clock::now();
    CHECK(!session.exchange(query(0x80)));
    const auto asked = bridge.methods().size();
    CHECK(asked > 3 && Clock::now() - started < 1000ms);
    // Whoever has it keeps it. The rest of the frame doesn't wait as well.
    CHECK(!session.exchange(query(0x80)));
    CHECK(bridge.methods().size() == asked + 1);
}

void no_resend_after_disconnect()
{
    FakeBridge bridge;
    bridge.transact = FakeBridge::Transact::Hangup;
    RouteSession session(bridge.connector(), token);
    CHECK(!session.exchange(query(0x80)));
    bridge.transact = FakeBridge::Transact::Matched;
    CHECK(session.exchange(query(0x80)));
    using List = std::vector<std::string>;
    CHECK(bridge.connects == 2);
    CHECK(bridge.methods() == (List {"hello", "acquire-lease", "transact", "hello", "acquire-lease", "transact"}));
}

void interrupt_ends_a_stuck_exchange()
{
    FakeBridge bridge;
    bridge.transact = FakeBridge::Transact::Hang;
    RouteSession session(bridge.connector(), token);
    std::thread stopper([&session] { std::this_thread::sleep_for(50ms); session.interrupt(); });
    const auto started = Clock::now();
    CHECK(!session.exchange(query(0x80)));
    CHECK(Clock::now() - started < 1500ms);
    stopper.join();
    CHECK(!session.exchange(query(0x80)));
    CHECK(bridge.connects == 1);
}

void responses_handed_out_once()
{
    FakeBridge bridge;
    RouteSession session(bridge.connector(), token);
    hid_device* device = session.hid();
    unsigned char buffer[91] {};
    const Report request = query(0x80);
    std::copy(request.begin(), request.end(), buffer + 1);
    CHECK(hid_send_feature_report(device, buffer, sizeof(buffer)) == 91);
    unsigned char answer[91] {};
    CHECK(hid_get_feature_report(device, answer, sizeof(answer)) == 91);
    CHECK(answer[0] == 0 && answer[1] == 0x02 && answer[2] == 0x1f && answer[8] == 0x80);
    CHECK(hid_get_feature_report(device, answer, sizeof(answer)) == -1);
    CHECK(hid_send_feature_report(device, buffer, 90) == -1);
    hid_close(device);
}

} // namespace

int main()
{
    a_burst_holds_one_lease();
    refused_report_frees_device();
    busy_device_is_asked_again();
    busy_device_left_alone();
    no_resend_after_disconnect();
    interrupt_ends_a_stuck_exchange();
    responses_handed_out_once();
    return finish("route session");
}
