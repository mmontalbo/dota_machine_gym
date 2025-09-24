-- libraries/mock_http_client.lua
-- Mock HTTP client for testing

local Logger = require("libraries/logger")
local MockHttpClient = {}

function MockHttpClient.Init()
    -- No-op for mock
    Logger.info("MOCK_HTTP", "Init called")
end

function MockHttpClient.Ping(callback)
    -- Default behavior - can be overridden in tests
    callback(true, {message = "Pong from mock"})
end

function MockHttpClient.SendRequest(path, data, callback)
    -- Default behavior - can be overridden in tests
    if path == "/commands" then
        callback(true, {commands = {}})
    else
        callback(false, {message = "Not Found"})
    end
end

function MockHttpClient.SendEvent(eventType, eventData)
    -- Default behavior - can be overridden in tests
    Logger.info("MOCK_HTTP", "Event sent: " .. eventType)
    return true
end

return MockHttpClient
