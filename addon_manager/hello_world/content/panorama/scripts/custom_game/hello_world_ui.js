"use strict";

// Hello World UI JavaScript

var g_PlayerID = -1;
var g_UIVisible = true;

function OnGreetButtonPressed() {
    $.Msg("[HELLO_WORLD] Greet button pressed!");
    
    // Send event to Lua
    GameEvents.SendCustomGameEventToServer("hello_world_button_pressed", {
        PlayerID: g_PlayerID,
        buttonType: "greet"
    });
    
    // Update UI
    $("#MessageText").text = "Hello button pressed! Check console for response.";
    $("#MessageText").AddClass("Highlight");
    $.Schedule(2.0, function() {
        $("#MessageText").RemoveClass("Highlight");
    });
}

function OnInfoButtonPressed() {
    $.Msg("[HELLO_WORLD] Info button pressed!");
    
    // Request game info from server
    GameEvents.SendCustomGameEventToServer("hello_world_button_pressed", {
        PlayerID: g_PlayerID,
        buttonType: "info"
    });
    
    // Also request specific game info
    GameEvents.SendCustomGameEventToServer("request_game_info", {
        PlayerID: g_PlayerID
    });
}

function OnHideButtonPressed() {
    $.Msg("[HELLO_WORLD] Hide button pressed!");
    
    g_UIVisible = !g_UIVisible;
    
    if (g_UIVisible) {
        $("#HelloWorldContainer").RemoveClass("Hidden");
        $("#HideButton").GetChild(0).text = "Hide UI";
    } else {
        $("#HelloWorldContainer").AddClass("Hidden");
        $("#HideButton").GetChild(0).text = "Show UI";
    }
}

// Event Handlers from Lua
function OnHelloWorldWelcome(data) {
    $.Msg("[HELLO_WORLD] Welcome message received:", data);
    
    $("#MessageText").text = data.message + " Playing as: " + data.heroName;
    
    // Animate the welcome
    $("#HelloWorldContainer").AddClass("Welcome");
    $.Schedule(3.0, function() {
        $("#HelloWorldContainer").RemoveClass("Welcome");
    });
}

function OnHelloWorldShowMessage(data) {
    $.Msg("[HELLO_WORLD] Show message:", data);
    
    $("#MessageText").text = data.message;
    
    // Add style based on message type
    $("#MessageText").RemoveClass("InfoMessage");
    $("#MessageText").RemoveClass("SuccessMessage");
    $("#MessageText").RemoveClass("WarningMessage");
    
    if (data.type === "success") {
        $("#MessageText").AddClass("SuccessMessage");
    } else if (data.type === "warning") {
        $("#MessageText").AddClass("WarningMessage");
    } else {
        $("#MessageText").AddClass("InfoMessage");
    }
}

function OnHelloWorldGoldGiven(data) {
    $.Msg("[HELLO_WORLD] Gold given:", data);
    
    $("#MessageText").text = "You received " + data.amount + " gold!";
    $("#MessageText").AddClass("GoldMessage");
    
    $.Schedule(2.0, function() {
        $("#MessageText").RemoveClass("GoldMessage");
    });
}

function OnHelloWorldUpdateInfo(data) {
    $.Msg("[HELLO_WORLD] Update info:", data);
    
    // Update game info panel
    var minutes = Math.floor(data.gameTime / 60);
    var seconds = Math.floor(data.gameTime % 60);
    $("#GameTimeLabel").text = "Game Time: " + minutes + ":" + (seconds < 10 ? "0" : "") + seconds;
    $("#PlayerCountLabel").text = "Players: " + data.playerCount;
    
    if (data.customMessage) {
        $("#MessageText").text = data.customMessage;
    }
}

function OnHelloWorldGameInfoResponse(data) {
    $.Msg("[HELLO_WORLD] Game info response:", data);
    
    // Update UI with game state
    var stateText = "Unknown";
    switch(data.state) {
        case 2: // DOTA_GAMERULES_STATE_HERO_SELECTION
            stateText = "Hero Selection";
            break;
        case 4: // DOTA_GAMERULES_STATE_GAME_IN_PROGRESS
            stateText = "In Progress";
            break;
        case 5: // DOTA_GAMERULES_STATE_POST_GAME
            stateText = "Post Game";
            break;
    }
    
    $("#GameStateLabel").text = "State: " + stateText;
}

function OnHelloWorldInitUI(data) {
    $.Msg("[HELLO_WORLD] Init UI for player:", data.playerID);
    g_PlayerID = data.playerID;
    
    // Show the UI
    $("#HelloWorldContainer").RemoveClass("Hidden");
}

// Update loop
function UpdateUI() {
    // Check for updates from CustomNetTables
    var gameInfo = CustomNetTables.GetTableValue("hello_world", "game_info");
    if (gameInfo) {
        var minutes = Math.floor(gameInfo.time / 60);
        var seconds = Math.floor(gameInfo.time % 60);
        $("#GameTimeLabel").text = "Game Time: " + minutes + ":" + (seconds < 10 ? "0" : "") + seconds;
    }
    
    $.Schedule(0.1, UpdateUI);
}

// Initialization
(function() {
    $.Msg("[HELLO_WORLD] Panorama UI loaded!");
    
    // Get local player ID
    g_PlayerID = Players.GetLocalPlayer();
    
    // Register event listeners
    GameEvents.Subscribe("hello_world_welcome", OnHelloWorldWelcome);
    GameEvents.Subscribe("hello_world_show_message", OnHelloWorldShowMessage);
    GameEvents.Subscribe("hello_world_gold_given", OnHelloWorldGoldGiven);
    GameEvents.Subscribe("hello_world_update_info", OnHelloWorldUpdateInfo);
    GameEvents.Subscribe("hello_world_game_info_response", OnHelloWorldGameInfoResponse);
    GameEvents.Subscribe("hello_world_init_ui", OnHelloWorldInitUI);
    
    // Start update loop
    UpdateUI();
    
    // Hide initially until initialized
    $("#HelloWorldContainer").AddClass("Hidden");
})();